//! The browse walk against a server that these tests describe (specification 11, "Communication
//! discovery scope and symbol browsing").

use std::cell::RefCell;

use ::opcua::types::{ExpandedNodeId, LocalizedText};

use super::*;

/// A server with the nodes that a test gives it.
struct Server {
    children: HashMap<NodeId, Vec<ReferenceDescription>>,
    /// The type, the value rank and the access level of each variable.
    variables: HashMap<NodeId, (NodeId, i32, u8)>,
    /// The type that each type of its own is derived from.
    bases: HashMap<NodeId, NodeId>,
    /// How many references it gives at once.
    page: usize,
    /// How many nodes it takes with one request.
    most: usize,
    /// The nodes that it was asked for.
    asked: RefCell<Vec<NodeId>>,
}

impl Server {
    /// A server whose Objects folder holds what `add` puts there.
    fn new(add: impl FnOnce(&mut Self)) -> Self {
        let mut server = Self {
            children: HashMap::new(),
            variables: HashMap::new(),
            bases: HashMap::new(),
            page: 1_000,
            most: 1_000,
            asked: RefCell::default(),
        };
        add(&mut server);
        server
    }

    fn put(&mut self, parent: &NodeId, name: &str, class: NodeClass, by: ReferenceTypeId) -> NodeId {
        // The identity holds the place, so that two nodes can have one name.
        let id = NodeId::new(2, format!("{parent}/{name}"));
        self.link(parent, &id, name, class, by);
        id
    }

    fn link(
        &mut self,
        parent: &NodeId,
        id: &NodeId,
        name: &str,
        class: NodeClass,
        by: ReferenceTypeId,
    ) {
        self.children
            .entry(parent.clone())
            .or_default()
            .push(ReferenceDescription {
                reference_type_id: by.into(),
                is_forward: true,
                node_id: ExpandedNodeId::new(id.clone()),
                browse_name: QualifiedName::new(2, name),
                display_name: LocalizedText::new("", name),
                node_class: class,
                type_definition: ExpandedNodeId::null(),
            });
    }

    fn group(&mut self, parent: &NodeId, name: &str) -> NodeId {
        self.put(parent, name, NodeClass::Object, ReferenceTypeId::Organizes)
    }

    /// A variable that may be read and written, of the type `data_type`.
    fn variable(&mut self, parent: &NodeId, name: &str, data_type: NodeId, rank: i32) -> NodeId {
        let by = ReferenceTypeId::HasComponent;
        let id = self.put(parent, name, NodeClass::Variable, by);
        self.variables.insert(id.clone(), (data_type, rank, 0b11));
        id
    }

    /// The bytes of a continuation point: the node's place in `asked`, and the next reference.
    fn page_of(&self, node: usize, from: usize) -> BrowseResult {
        let id = self.asked.borrow()[node].clone();
        let all = self.children.get(&id).cloned().unwrap_or_default();
        let to = all.len().min(from + self.page);
        BrowseResult {
            status_code: StatusCode::Good,
            continuation_point: if to < all.len() {
                ByteString::from(format!("{node} {to}").into_bytes())
            } else {
                ByteString::null()
            },
            references: Some(all[from..to].to_vec()),
        }
    }
}

impl OpcUaBrowseSource for Server {
    fn browse(
        &self,
        nodes: &[NodeId],
        direction: BrowseDirection,
    ) -> Result<Vec<BrowseResult>, StatusCode> {
        if nodes.len() > self.most {
            return Err(StatusCode::BadTooManyOperations);
        }
        Ok(nodes
            .iter()
            .map(|id| {
                if direction == BrowseDirection::Inverse {
                    let mut up = Self::new(|_| ());
                    if let Some(base) = self.bases.get(id) {
                        let (class, by) = (NodeClass::DataType, ReferenceTypeId::HasSubtype);
                        up.link(id, base, "base", class, by);
                    }
                    up.asked.borrow_mut().push(id.clone());
                    return up.page_of(0, 0);
                }
                self.asked.borrow_mut().push(id.clone());
                let node = self.asked.borrow().len() - 1;
                self.page_of(node, 0)
            })
            .collect())
    }

    fn browse_next(&self, points: &[ByteString]) -> Result<Vec<BrowseResult>, StatusCode> {
        Ok(points
            .iter()
            .map(|point| {
                let text = String::from_utf8(point.as_ref().to_vec()).expect("a point of this server");
                let (node, from) = text.split_once(' ').expect("a node and a place");
                self.page_of(node.parse().expect("a node"), from.parse().expect("a place"))
            })
            .collect())
    }

    fn read(&self, attributes: &[(NodeId, AttributeId)]) -> Result<Vec<DataValue>, StatusCode> {
        if attributes.len() > self.most {
            return Err(StatusCode::BadTooManyOperations);
        }
        Ok(attributes
            .iter()
            .map(|(id, attribute)| {
                let (data_type, rank, access) = &self.variables[id];
                DataValue::value_only(match attribute {
                    AttributeId::DataType => Variant::from(data_type.clone()),
                    AttributeId::ValueRank => Variant::from(*rank),
                    AttributeId::UserAccessLevel => Variant::from(*access),
                    other => panic!("the walk does not need {other:?}"),
                })
            })
            .collect())
    }
}

const NO_LIMITS: Limits = Limits {
    nodes: usize::MAX,
    bytes: usize::MAX,
    time: Duration::MAX,
};
const FLOAT: u32 = 10;

fn objects() -> NodeId {
    NodeId::objects_folder_id()
}

/// A built-in type.
fn built_in(number: u32) -> NodeId {
    NodeId::new(0, number)
}

fn browsed(server: &Server) -> OpcUaBrowseResult {
    browse_tree(server, None, NO_LIMITS).expect("a browse")
}

/// Every path of `nodes` with its type, one below the other.
fn lines(nodes: &[OpcUaBrowseNode]) -> Vec<String> {
    nodes
        .iter()
        .flat_map(|node| {
            let open = if node.unread { " …" } else { "" };
            let own = format!("{}: {}{open}", node.path, node.data_type);
            std::iter::once(own).chain(lines(&node.children))
        })
        .collect()
}

#[test]
fn every_page_of_a_group_is_read() {
    // A walk that reads only the first answer shows two of the five variables.
    let mut server = Server::new(|server| {
        for name in ["A", "B", "C", "D", "E"] {
            server.variable(&objects(), name, built_in(FLOAT), -1);
        }
    });
    server.page = 2;

    let result = browsed(&server);

    assert_eq!(
        lines(&result.nodes),
        ["A: float", "B: float", "C: float", "D: float", "E: float"]
    );
    assert!(result.warnings.is_empty());
}

#[test]
fn a_variable_deep_in_a_controller_is_reached() {
    // A CODESYS controller holds its global variables eight levels below the Objects folder. A walk
    // that ends after four levels, as it did until December 2026, never shows one.
    let server = Server::new(|server| {
        let mut at = objects();
        for name in [
            "DeviceSet",
            "Controller",
            "Resources",
            "Application",
            "GlobalVars",
            "GVL",
            "Motor",
        ] {
            at = server.group(&at, name);
        }
        server.variable(&at, "Speed", built_in(FLOAT), -1);
    });

    assert_eq!(
        lines(&browsed(&server).nodes).last().map(String::as_str),
        Some("DeviceSet/Controller/Resources/Application/GlobalVars/GVL/Motor/Speed: float")
    );
}

#[test]
fn the_servers_own_description_waits_until_it_is_asked_for() {
    // `Server` holds hundreds of diagnostic nodes and comes first on most servers. Read with the
    // rest, it costs seconds and room that the machine's variables need. Left out, nobody could
    // reach it.
    let server = Server::new(|server| {
        let own = built_in(2253);
        let (class, by) = (NodeClass::Object, ReferenceTypeId::Organizes);
        server.link(&objects(), &own, "Server", class, by);
        server.variable(&own, "State", built_in(6), -1);
        server.variable(&objects(), "Level", built_in(FLOAT), -1);
    });

    assert_eq!(
        lines(&browsed(&server).nodes),
        ["Server: object …", "Level: float"]
    );
    assert!(!server.asked.borrow().contains(&built_in(2253)));

    let below = browse_tree(&server, Some(built_in(2253)), NO_LIMITS).expect("a browse");
    assert_eq!(lines(&below.nodes), ["State: int32"]);
}

#[test]
fn what_describes_a_variable_is_no_variable() {
    // An analog value carries its range and unit as properties. Shown as children, they turn the
    // value into a group that nobody can choose. A part of a structure is a variable.
    let server = Server::new(|server| {
        let level = server.variable(&objects(), "Level", built_in(FLOAT), -1);
        let (class, by) = (NodeClass::Variable, ReferenceTypeId::HasProperty);
        let range = server.put(&level, "EURange", class, by);
        server.variables.insert(range, (built_in(884), -1, 0b01));
        let motor = server.variable(&objects(), "Motor", NodeId::new(3, 9000), -1);
        server.variable(&motor, "Speed", built_in(FLOAT), -1);
    });

    assert_eq!(
        lines(&browsed(&server).nodes),
        ["Level: float", "Motor: unknown", "Motor/Speed: float"]
    );
}

#[test]
fn a_type_of_the_servers_own_is_known_by_the_type_it_is_derived_from() {
    // A Siemens WORD is `ns=3;i=3002`, derived from UInt16. Known only by its number, no WORD, BYTE
    // or TIME of such a controller can be chosen. An array has the type of its elements, which one
    // variable of the program cannot take.
    let word = NodeId::new(3, 3002);
    let date = NodeId::new(3, 11);
    let server = Server::new(|server| {
        server.variable(&objects(), "Status", word.clone(), -1);
        server.variable(&objects(), "Mask", NodeId::new(3, 3001), -1);
        server.variable(&objects(), "Recipe", word.clone(), 1);
        server.variable(&objects(), "Mode", NodeId::new(3, 77), -1);
        server.variable(&objects(), "Built", date.clone(), -1);
        server.bases = HashMap::from([
            (word.clone(), built_in(5)),
            (NodeId::new(3, 3001), built_in(3)),
            // An enumeration of the machine: two steps to `Enumeration`.
            (NodeId::new(3, 77), NodeId::new(3, 76)),
            (NodeId::new(3, 76), built_in(29)),
            (date, built_in(13)),
        ]);
    });

    assert_eq!(
        lines(&browsed(&server).nodes),
        [
            "Status: uint16",
            "Mask: byte",
            "Recipe: unknown",
            "Mode: int32",
            "Built: unknown"
        ]
    );
}

#[test]
fn a_server_that_takes_few_nodes_at_once_is_asked_in_parts() {
    // A small controller refuses a request for a hundred nodes. A walk that gives up there shows
    // nothing of it.
    let mut server = Server::new(|server| {
        for number in 0..45 {
            server.variable(&objects(), &format!("V{number}"), built_in(1), -1);
        }
    });
    server.most = 10;

    let nodes = browsed(&server).nodes;

    assert_eq!(nodes.len(), 45);
    assert!(nodes.iter().all(|node| node.data_type == "bool" && node.writable));
}

#[test]
fn what_did_not_fit_is_read_from_where_the_walk_stopped() {
    // A controller with more variables than one answer holds. Without a mark on the group that was
    // not read, it looks empty, and its variables are out of reach.
    let server = Server::new(|server| {
        for name in ["Pump", "Valve"] {
            let group = server.group(&objects(), name);
            server.variable(&group, "Run", built_in(1), -1);
            server.variable(&group, "Fault", built_in(1), -1);
        }
    });
    server.asked.borrow_mut().clear();
    let small = Limits {
        nodes: 4,
        ..NO_LIMITS
    };

    let result = browse_tree(&server, None, small).expect("a browse");

    assert_eq!(
        lines(&result.nodes),
        ["Pump: object", "Pump/Run: bool", "Pump/Fault: bool", "Valve: object …"]
    );
    let valve = result.nodes[1].id.parse().expect("a node id");
    let rest = browse_tree(&server, Some(valve), small).expect("a browse");
    assert_eq!(lines(&rest.nodes), ["Run: bool", "Fault: bool"]);
}

#[test]
fn a_group_that_no_answer_can_hold_says_how_much_is_shown() {
    let server = Server::new(|server| {
        let recipe = server.group(&objects(), "Recipe");
        for number in 0..9 {
            server.variable(&recipe, &format!("[{number}]"), built_in(FLOAT), -1);
        }
    });
    let small = Limits {
        nodes: 5,
        ..NO_LIMITS
    };

    let result = browse_tree(&server, None, small).expect("a browse");

    assert_eq!(result.nodes[0].children.len(), 4);
    assert_eq!(
        result.warnings,
        ["Recipe has 9 entries, of which the first 4 are shown."]
    );
}

#[test]
fn a_server_that_leads_back_to_itself_ends() {
    // Nothing in OPC UA forbids a loop. Followed, it fills the whole answer with one group.
    let server = Server::new(|server| {
        let line = server.group(&objects(), "Line");
        let cell = server.group(&line, "Cell");
        let (class, by) = (NodeClass::Object, ReferenceTypeId::Organizes);
        server.link(&cell, &line, "Line", class, by);
    });

    assert_eq!(
        lines(&browsed(&server).nodes),
        [
            "Line: object",
            "Line/Cell: object",
            "Line/Cell/Line: object …"
        ]
    );
}
