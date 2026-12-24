//! The OPC UA browse walk (specification 11, "Communication discovery scope and symbol browsing").
//!
//! The walk reads a server level by level, many nodes with each request, so that what lies near the
//! top is always complete and a server with thousands of variables answers in seconds. It stops at
//! its limits; every node whose children it did not read says so, and a later walk starts there.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use ::opcua::client::prelude::{AttributeService, Session, ViewService};
use ::opcua::types::{
    AttributeId, BrowseDescription, BrowseDescriptionResultMask, BrowseDirection, BrowseResult,
    ByteString, DataValue, Identifier, NodeClass, NodeClassMask, NodeId, QualifiedName,
    ReadValueId, ReferenceDescription, ReferenceTypeId, StatusCode, TimestampsToReturn, UAString,
    Variant,
};

use super::{localized_text, opcua_status_error, OpcUaBrowseNode, OpcUaBrowseResult, RuntimeError};

/// How many nodes one request asks for. A server that takes fewer gets smaller requests.
const NODES_PER_REQUEST: usize = 100;

/// How many steps lead from a server's own type to the type that carries its values.
const TYPE_STEPS: usize = 8;

/// The server's own description, which holds no variable of a machine: its children are read when
/// they are asked for.
const DESCRIPTIONS_OF_THE_SERVER: [u32; 3] = [2253, 23470, 31915];

/// The word of a variable that the client cannot read, such as an array or a structure.
const UNKNOWN: &str = "unknown";

/// What a node's entry in the answer takes beside its names.
const BYTES_PER_NODE: usize = 140;

/// How much one walk reads at most.
#[derive(Debug, Clone, Copy)]
pub(super) struct Limits {
    /// The nodes.
    pub(super) nodes: usize,
    /// The bytes that the answer takes.
    pub(super) bytes: usize,
    /// The time. A request that runs is awaited.
    pub(super) time: Duration,
}

impl Limits {
    /// The answer fits into one line of the control protocol, and a slow server still answers
    /// before the one who asked gives up.
    pub(super) const ONE_ANSWER: Self = Self {
        nodes: 4_000,
        bytes: 800_000,
        time: Duration::from_secs(8),
    };
}

/// The services of a server that the walk needs: a session, or the server of a test.
pub(super) trait OpcUaBrowseSource {
    /// The references of each of `nodes` in `direction`.
    fn browse(
        &self,
        nodes: &[NodeId],
        direction: BrowseDirection,
    ) -> Result<Vec<BrowseResult>, StatusCode>;

    /// The next references of each of `points`.
    fn browse_next(&self, points: &[ByteString]) -> Result<Vec<BrowseResult>, StatusCode>;

    /// One attribute of a node for each of `attributes`.
    fn read(&self, attributes: &[(NodeId, AttributeId)]) -> Result<Vec<DataValue>, StatusCode>;
}

/// The live-session browse source.
pub(super) struct SessionBrowseSource<'a> {
    pub(super) session: &'a Session,
}

impl OpcUaBrowseSource for SessionBrowseSource<'_> {
    fn browse(
        &self,
        nodes: &[NodeId],
        direction: BrowseDirection,
    ) -> Result<Vec<BrowseResult>, StatusCode> {
        // Down: what a node contains. Up: the type that a type is derived from.
        let (reference, classes) = if direction == BrowseDirection::Forward {
            (
                ReferenceTypeId::HierarchicalReferences,
                NodeClassMask::OBJECT | NodeClassMask::VARIABLE,
            )
        } else {
            (ReferenceTypeId::HasSubtype, NodeClassMask::DATA_TYPE)
        };
        let descriptions: Vec<BrowseDescription> = nodes
            .iter()
            .map(|node_id| BrowseDescription {
                node_id: node_id.clone(),
                browse_direction: direction,
                reference_type_id: reference.into(),
                include_subtypes: true,
                node_class_mask: classes.bits(),
                result_mask: BrowseDescriptionResultMask::all().bits(),
            })
            .collect();
        Ok(self.session.browse(&descriptions)?.unwrap_or_default())
    }

    fn browse_next(&self, points: &[ByteString]) -> Result<Vec<BrowseResult>, StatusCode> {
        Ok(self.session.browse_next(false, points)?.unwrap_or_default())
    }

    fn read(&self, attributes: &[(NodeId, AttributeId)]) -> Result<Vec<DataValue>, StatusCode> {
        let ids: Vec<ReadValueId> = attributes
            .iter()
            .map(|(node_id, attribute)| ReadValueId {
                node_id: node_id.clone(),
                attribute_id: *attribute as u32,
                index_range: UAString::null(),
                data_encoding: QualifiedName::null(),
            })
            .collect();
        self.session.read(&ids, TimestampsToReturn::Neither, 0.0)
    }
}

/// A node of the walk, with the place of its parent in the walk's list.
struct Found {
    parent: Option<usize>,
    id: NodeId,
    name: String,
    path: String,
    /// The type, its word and whether the user may write, of a variable.
    variable: Option<(String, &'static str, bool)>,
    is_variable: bool,
    /// Whether the node may have children that this walk did not read.
    unread: bool,
}

impl Found {
    /// Whether the node carries one value that the client can read.
    fn is_value(&self) -> bool {
        self.variable
            .as_ref()
            .is_some_and(|(_, word, _)| *word != UNKNOWN)
    }
}

/// Reads what is under `start`, or under the server's Objects folder.
pub(super) fn browse_tree(
    source: &dyn OpcUaBrowseSource,
    start: Option<NodeId>,
    limits: Limits,
) -> Result<OpcUaBrowseResult, RuntimeError> {
    let root = start.unwrap_or_else(NodeId::objects_folder_id);
    let mut walk = Walk {
        source,
        limits,
        begun: Instant::now(),
        batch: NODES_PER_REQUEST,
        found: Vec::new(),
        bytes: 0,
        types: HashMap::new(),
        warnings: Vec::new(),
    };
    // A number or a text rarely has anything below it, so those are looked at last.
    let mut groups: VecDeque<(Option<usize>, NodeId)> = VecDeque::from([(None, root.clone())]);
    let mut values: VecDeque<(Option<usize>, NodeId)> = VecDeque::new();
    let mut seen: HashSet<NodeId> = HashSet::from([root]);
    while !walk.is_full() {
        let next = if groups.is_empty() {
            &mut values
        } else {
            &mut groups
        };
        if next.is_empty() {
            break;
        }
        let asked: Vec<_> = next.drain(..walk.batch.min(next.len())).collect();
        let first = walk.found.len();
        walk.expand(&asked)?;
        walk.read_variables(first)?;
        for place in first..walk.found.len() {
            let node = &walk.found[place];
            // The server's address space may lead back to a node that was read before.
            if describes_the_server(&node.id) || !seen.insert(node.id.clone()) {
                continue;
            }
            let queue = if node.is_value() {
                &mut values
            } else {
                &mut groups
            };
            queue.push_back((Some(place), node.id.clone()));
        }
    }
    Ok(OpcUaBrowseResult {
        nodes: tree(walk.found),
        warnings: walk.warnings,
    })
}

/// One walk over a server.
struct Walk<'a> {
    source: &'a dyn OpcUaBrowseSource,
    limits: Limits,
    begun: Instant,
    /// How many nodes the server takes with one request.
    batch: usize,
    found: Vec<Found>,
    bytes: usize,
    /// The word of each type of the server's own.
    types: HashMap<NodeId, &'static str>,
    warnings: Vec<String>,
}

impl Walk<'_> {
    fn is_full(&self) -> bool {
        self.has_no_room() || (!self.found.is_empty() && self.begun.elapsed() >= self.limits.time)
    }

    fn has_no_room(&self) -> bool {
        self.found.len() >= self.limits.nodes || self.bytes >= self.limits.bytes
    }

    /// Reads the children of each of `asked`, a node with its place, while there is room.
    fn expand(&mut self, asked: &[(Option<usize>, NodeId)]) -> Result<(), RuntimeError> {
        let ids: Vec<NodeId> = asked.iter().map(|(_, id)| id.clone()).collect();
        for ((parent, _), references) in asked.iter().zip(self.children(&ids)?) {
            if self.has_no_room() {
                return Ok(());
            }
            let count = references.len();
            for (place, reference) in references.into_iter().enumerate() {
                if self.has_no_room() {
                    let group = parent.map_or("The group", |parent| &self.found[parent].path);
                    self.warnings.push(format!(
                        "{group} has {count} entries, of which the first {place} are shown."
                    ));
                    break;
                }
                self.add(*parent, reference);
            }
            if let Some(parent) = parent {
                self.found[*parent].unread = false;
            }
        }
        Ok(())
    }

    /// The references of each of `nodes`, every page of them.
    fn children(&mut self, nodes: &[NodeId]) -> Result<Vec<Vec<ReferenceDescription>>, RuntimeError> {
        let mut all = Vec::with_capacity(nodes.len());
        for result in self.browse(nodes, BrowseDirection::Forward)? {
            let mut references = result.references.unwrap_or_default();
            let mut point = result.continuation_point;
            while !point.is_null() {
                let page = self
                    .source
                    .browse_next(std::slice::from_ref(&point))
                    .map_err(opcua_status_error)?
                    .into_iter()
                    .next()
                    .filter(|page| page.status_code.is_good());
                let Some(page) = page else { break };
                references.extend(page.references.unwrap_or_default());
                point = page.continuation_point;
            }
            all.push(references);
        }
        Ok(all)
    }

    /// The first page of each of `nodes`. A server that takes fewer nodes with one request is asked
    /// in smaller parts, and a node that it had no room to continue is asked alone.
    fn browse(
        &mut self,
        nodes: &[NodeId],
        direction: BrowseDirection,
    ) -> Result<Vec<BrowseResult>, RuntimeError> {
        let mut results = Vec::with_capacity(nodes.len());
        while results.len() < nodes.len() {
            let left = &nodes[results.len()..];
            let part = &left[..self.batch.min(left.len())];
            match self.source.browse(part, direction) {
                Ok(answers) if answers.len() == part.len() => results.extend(answers),
                Ok(_) if part.len() == 1 => results.push(nothing()),
                Ok(_) => self.batch = part.len() / 2,
                Err(refused) if part.len() == 1 || !refused.is_too_many() => {
                    return Err(opcua_status_error(refused))
                }
                Err(_) => self.batch = part.len() / 2,
            }
        }
        for (node, result) in nodes.iter().zip(&mut results) {
            if nodes.len() > 1 && result.status_code == StatusCode::BadNoContinuationPoints {
                let alone = self
                    .source
                    .browse(std::slice::from_ref(node), direction)
                    .map_err(opcua_status_error)?;
                *result = alone.into_iter().next().unwrap_or_else(nothing);
            }
        }
        Ok(results)
    }

    fn add(&mut self, parent: Option<usize>, reference: ReferenceDescription) {
        let id = reference.node_id.node_id;
        // What describes a variable, such as its unit, is no variable of the machine.
        let describes_a_variable = parent.is_some_and(|parent| self.found[parent].is_variable)
            && reference.reference_type_id == Into::<NodeId>::into(ReferenceTypeId::HasProperty);
        if id.is_null() || describes_a_variable {
            return;
        }
        let name = localized_text(reference.display_name)
            .unwrap_or_else(|| reference.browse_name.name.to_string());
        let path = match parent {
            Some(parent) => format!("{}/{name}", self.found[parent].path),
            None => name.clone(),
        };
        self.bytes += BYTES_PER_NODE + 2 * id.to_string().len() + name.len() + path.len();
        self.found.push(Found {
            parent,
            id,
            name,
            path,
            variable: None,
            is_variable: reference.node_class == NodeClass::Variable,
            unread: true,
        });
    }

    /// Reads the type and the access of the variables from `first` on.
    fn read_variables(&mut self, first: usize) -> Result<(), RuntimeError> {
        const READ: [AttributeId; 3] = [
            AttributeId::DataType,
            AttributeId::ValueRank,
            AttributeId::UserAccessLevel,
        ];
        let variables: Vec<usize> = (first..self.found.len())
            .filter(|place| self.found[*place].is_variable)
            .collect();
        let mut read = Vec::with_capacity(variables.len());
        while read.len() < variables.len() {
            let left = &variables[read.len()..];
            let part = &left[..self.batch.min(left.len())];
            let asked: Vec<(NodeId, AttributeId)> = part
                .iter()
                .flat_map(|place| READ.map(|attribute| (self.found[*place].id.clone(), attribute)))
                .collect();
            match self.source.read(&asked) {
                Ok(values) if values.len() == asked.len() => {
                    read.extend(values.chunks(READ.len()).map(facts));
                }
                // A server that answers no attributes still has its tree.
                Ok(_) | Err(_) if part.len() == 1 => read.push(Facts::default()),
                Err(refused) if !refused.is_too_many() => {
                    read.extend(part.iter().map(|_| Facts::default()));
                }
                Ok(_) | Err(_) => self.batch = part.len() / 2,
            }
        }
        let mut unknown: Vec<NodeId> = read
            .iter()
            .filter_map(|facts| facts.data_type.clone())
            .filter(|data_type| {
                word_of(data_type).is_none() && !self.types.contains_key(data_type)
            })
            .collect();
        unknown.sort_by_key(ToString::to_string);
        unknown.dedup();
        self.learn(&unknown)?;
        for (place, facts) in variables.into_iter().zip(read) {
            let word = facts
                .data_type
                .as_ref()
                .filter(|_| !facts.is_array)
                .and_then(|data_type| {
                    word_of(data_type).or_else(|| self.types.get(data_type).copied())
                })
                .unwrap_or(UNKNOWN);
            let type_id = facts
                .data_type
                .map_or_else(|| "Value".to_owned(), |data_type| data_type.to_string());
            self.found[place].variable = Some((type_id, word, facts.writable));
        }
        Ok(())
    }

    /// Finds the built-in type behind each of the server's own `types`: a Siemens WORD is a UInt16.
    fn learn(&mut self, types: &[NodeId]) -> Result<(), RuntimeError> {
        let mut open: Vec<(NodeId, NodeId)> = types
            .iter()
            .map(|data_type| (data_type.clone(), data_type.clone()))
            .collect();
        for _ in 0..TYPE_STEPS {
            if open.is_empty() {
                break;
            }
            let asked: Vec<NodeId> = open.iter().map(|(_, at)| at.clone()).collect();
            let answers = self.browse(&asked, BrowseDirection::Inverse)?;
            open = open
                .into_iter()
                .zip(answers)
                .filter_map(|((data_type, _), answer)| {
                    let base = answer.references?.into_iter().next()?.node_id.node_id;
                    match word_of(&base) {
                        Some(word) => {
                            self.types.insert(data_type, word);
                            None
                        }
                        None => Some((data_type, base)),
                    }
                })
                .collect();
        }
        Ok(())
    }
}

/// The answer about a node without references.
fn nothing() -> BrowseResult {
    BrowseResult {
        status_code: StatusCode::Good,
        continuation_point: ByteString::null(),
        references: None,
    }
}

/// What a server says about one variable.
#[derive(Default)]
struct Facts {
    data_type: Option<NodeId>,
    is_array: bool,
    writable: bool,
}

fn facts(values: &[DataValue]) -> Facts {
    let value = |place: usize| values.get(place).and_then(|value| value.value.as_ref());
    Facts {
        data_type: match value(0) {
            Some(Variant::NodeId(id)) => Some(id.as_ref().clone()),
            _ => None,
        },
        is_array: matches!(value(1), Some(Variant::Int32(0..))),
        writable: matches!(value(2), Some(Variant::Byte(bits)) if bits & 0b10 != 0),
    }
}

fn describes_the_server(id: &NodeId) -> bool {
    id.namespace == 0
        && matches!(&id.identifier, Identifier::Numeric(number)
            if DESCRIPTIONS_OF_THE_SERVER.contains(number))
}

/// The word of a built-in type that the client reads and writes.
fn word_of(data_type: &NodeId) -> Option<&'static str> {
    let Identifier::Numeric(number) = data_type.identifier else {
        return None;
    };
    if data_type.namespace != 0 {
        return None;
    }
    match number {
        1 => Some("bool"),
        2 => Some("sbyte"),
        3 => Some("byte"),
        4 => Some("int16"),
        5 => Some("uint16"),
        // An enumeration travels as an Int32.
        6 | 29 => Some("int32"),
        7 => Some("uint32"),
        8 => Some("int64"),
        9 => Some("uint64"),
        10 => Some("float"),
        11 => Some("double"),
        12 => Some("string"),
        _ => None,
    }
}

/// Puts every node under its parent.
fn tree(found: Vec<Found>) -> Vec<OpcUaBrowseNode> {
    let mut children: Vec<Vec<OpcUaBrowseNode>> = found.iter().map(|_| Vec::new()).collect();
    let mut top = Vec::new();
    // A parent always stands before its children.
    for (place, node) in found.into_iter().enumerate().rev() {
        let mut own = std::mem::take(&mut children[place]);
        own.reverse();
        let unread = node.unread && !node.is_value();
        let (data_type_id, data_type, writable) = node
            .variable
            .unwrap_or_else(|| ("Object".to_owned(), "object", false));
        let done = OpcUaBrowseNode {
            id: node.id.to_string(),
            name: node.name,
            path: node.path,
            data_type_id,
            data_type: data_type.to_owned(),
            writable,
            unread,
            children: own,
        };
        match node.parent {
            Some(parent) => children[parent].push(done),
            None => top.push(done),
        }
    }
    top.reverse();
    top
}

/// Whether a refusal says that one request asked too much.
trait TooMany {
    fn is_too_many(&self) -> bool;
}

impl TooMany for StatusCode {
    fn is_too_many(&self) -> bool {
        [
            StatusCode::BadTooManyOperations,
            StatusCode::BadRequestTooLarge,
            StatusCode::BadResponseTooLarge,
            StatusCode::BadEncodingLimitsExceeded,
        ]
        .contains(self)
    }
}

#[cfg(test)]
mod tests;
