use crate::Caps;
use crate::copy::plan::Op;

/// How the bytes of a file get from source to destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Route {
    /// The server copies or moves by itself; nothing crosses this machine.
    ServerSide,
    /// Read from the source and write to the destination through this machine.
    Stream,
}

#[cfg(test)]
mod tests;

/// Pure choice for one source and destination pair. `caps` are those of the shared server, if any.
pub(super) fn route(op: Op, same_server: bool, caps: Caps) -> Route {
    let server_side = match op {
        Op::Copy => caps.server_copy,
        Op::Move => caps.rename || caps.server_move,
    };
    if same_server && server_side {
        Route::ServerSide
    } else {
        Route::Stream
    }
}
