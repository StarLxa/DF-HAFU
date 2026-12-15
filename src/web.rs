use super::*;

// Compile only the public modules into the binary. No filesystem access at runtime.
macro_rules! javascript {
    ($name:literal) => {
        get(|| async {
            (
                [
                    ("content-type", "text/javascript; charset=utf-8"),
                    ("cache-control", "no-cache"),
                ],
                include_str!(concat!("../web/", $name)),
            )
        })
    };
}
pub(super) fn routes() -> Router<App> {
    Router::new()
        .route("/ledger.js", javascript!("ledger.js"))
        .route("/board.js", javascript!("board.js"))
        .route("/maps.js", javascript!("maps.js"))
        .route("/app.js", javascript!("app.js"))
        .route("/ui.js", javascript!("ui.js"))
        .route("/sync.js", javascript!("sync.js"))
        .route("/game.js", javascript!("game.js"))
        .route("/platform.js", javascript!("platform.js"))
        .route(
            "/app.css",
            get(|| async {
                (
                    [
                        ("content-type", "text/css; charset=utf-8"),
                        ("cache-control", "no-cache"),
                    ],
                    concat!(
                        include_str!("../web/app.css"),
                        "\n",
                        include_str!("../web/tasks.css"),
                        "\n",
                        include_str!("../web/board.css")
                    ),
                )
            }),
        )
}
