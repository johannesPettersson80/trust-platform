use super::{ControlRequest, ControlResponse, ControlState};

pub(super) fn dispatch(request: &ControlRequest, state: &ControlState) -> Option<ControlResponse> {
    let response = match request.r#type.as_str() {
        "comm.capabilities" => {
            super::super::comm_handlers::handle_comm_capabilities(request.id, state)
        }
        "comm.schema" => super::super::comm_handlers::handle_comm_schema(
            request.id,
            request.params.clone(),
            state,
        ),
        "comm.discover" => super::super::comm_handlers::handle_comm_discover(
            request.id,
            request.params.clone(),
            state,
        ),
        "comm.browse_symbols" => super::super::comm_handlers::handle_comm_browse_symbols(
            request.id,
            request.params.clone(),
            state,
        ),
        "comm.search.start" => super::super::comm_handlers::handle_comm_search_start(
            request.id,
            request.params.clone(),
            state,
        ),
        "comm.search.status" => super::super::comm_handlers::handle_comm_search_status(
            request.id,
            request.params.clone(),
            state,
        ),
        "comm.search.cancel" => super::super::comm_handlers::handle_comm_search_cancel(
            request.id,
            request.params.clone(),
            state,
        ),
        "comm.compare" => super::super::comm_handlers::handle_comm_compare(
            request.id,
            request.params.clone(),
            state,
        ),
        "comm.apply" => super::super::comm_handlers::handle_comm_apply(
            request.id,
            request.params.clone(),
            state,
        ),
        "comm.test" => super::super::comm_handlers::handle_comm_test(
            request.id,
            request.params.clone(),
            state.project_root.as_deref(),
        ),
        _ => return None,
    };
    Some(response)
}
