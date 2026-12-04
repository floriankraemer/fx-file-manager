use super::*;

fn caps(copy: bool, rename: bool, server_move: bool) -> Caps {
    Caps {
        server_copy: copy,
        rename,
        server_move,
        ..Caps::NONE
    }
}

#[test]
fn copy_stays_on_the_server_only_with_server_copy() {
    assert_eq!(
        route(Op::Copy, true, caps(true, false, false)),
        Route::ServerSide
    );
    assert_eq!(
        route(Op::Copy, true, caps(false, true, true)),
        Route::Stream
    );
}

#[test]
fn move_stays_on_the_server_with_rename_or_server_move() {
    assert_eq!(
        route(Op::Move, true, caps(false, true, false)),
        Route::ServerSide
    );
    assert_eq!(
        route(Op::Move, true, caps(false, false, true)),
        Route::ServerSide
    );
    assert_eq!(
        route(Op::Move, true, caps(true, false, false)),
        Route::Stream
    );
}

#[test]
fn different_servers_always_stream() {
    for op in [Op::Copy, Op::Move] {
        assert_eq!(route(op, false, caps(true, true, true)), Route::Stream);
    }
}
