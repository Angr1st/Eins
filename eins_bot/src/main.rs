mod strategy;

use std::{collections::HashMap, time::Duration};

use axum::{extract::State, http::StatusCode, routing::post, Json, Router};
use eins_lib::api::{
    JoinRequest, JoinResponse, JoinResponseState, MeResponse, PlayerResponse, Registration,
    RegistrationResponse,
};
use eins_lib::game::GameView;
use eins_lib::infrastructure::Player;
use reqwest::{Client, RequestBuilder};
use serde::{de::DeserializeOwned, Deserialize};
use strategy::{decide, Action, Strategy};
use tokio::time::sleep;
use uuid::Uuid;

#[derive(Clone)]
struct App {
    http: Client,
    server: String,
    strategies: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let server = args
        .next()
        .unwrap_or_else(|| "http://127.0.0.1:8080".into());
    let app = App {
        http: Client::builder()
            .timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()?,
        server: server.trim_end_matches('/').to_owned(),
        strategies: args
            .next()
            .unwrap_or_else(|| "eins_bot/strategies.json".into()),
    };
    app.load().await?;
    let port = args
        .next()
        .map(|p| p.parse::<u16>())
        .transpose()?
        .unwrap_or(8083);
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).await?;
    println!("Bot service listening on {}", listener.local_addr()?);
    axum::serve(
        listener,
        Router::new()
            .route("/bots", post(add_bot).get(strategies))
            .with_state(app),
    )
    .await?;
    Ok(())
}

impl App {
    async fn load(&self) -> std::io::Result<HashMap<String, Strategy>> {
        let data = tokio::fs::read(&self.strategies).await?;
        Ok(serde_json::from_slice(&data)?)
    }
}

async fn strategies(State(app): State<App>) -> Result<Json<Vec<String>>, ApiError> {
    let mut names: Vec<_> = app
        .load()
        .await
        .map_err(config_error)?
        .into_keys()
        .collect();
    names.sort();
    Ok(Json(names))
}

fn config_error(e: std::io::Error) -> ApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddBot {
    game_id: Uuid,
    game_code: Option<String>,
    nick: String,
    strategy: String,
}

type ApiError = (StatusCode, String);

async fn json<T: DeserializeOwned>(request: RequestBuilder) -> reqwest::Result<T> {
    request.send().await?.error_for_status()?.json().await
}

fn upstream(error: reqwest::Error) -> ApiError {
    (
        error.status().unwrap_or(StatusCode::BAD_GATEWAY),
        error.to_string(),
    )
}

async fn add_bot(
    State(app): State<App>,
    Json(request): Json<AddBot>,
) -> Result<(StatusCode, Json<PlayerResponse>), ApiError> {
    let strategy = app
        .load()
        .await
        .map_err(config_error)?
        .remove(&request.strategy)
        .ok_or((StatusCode::BAD_REQUEST, "Unknown strategy".into()))?;
    let RegistrationResponse { player } = json(
        app.http
            .post(format!("{}/player/register", app.server))
            .json(&Registration { nick: request.nick }),
    )
    .await
    .map_err(upstream)?;
    let bot = Bot {
        app,
        player,
        strategy,
    };
    let joined: JoinResponse = json(bot.post("/game/setup/join").json(&JoinRequest {
        game_id: request.game_id,
        game_code: request.game_code,
    }))
    .await
    .map_err(upstream)?;
    if joined.state != JoinResponseState::Success {
        return Err((
            StatusCode::CONFLICT,
            "Table full or incorrect game code".into(),
        ));
    }
    let public = PlayerResponse::from(&bot.player);
    tokio::spawn(bot.run());
    Ok((StatusCode::CREATED, Json(public)))
}

struct Bot {
    app: App,
    player: Player,
    strategy: Strategy,
}

impl Bot {
    fn post(&self, path: &str) -> RequestBuilder {
        self.app
            .http
            .post(format!("{}{path}", self.app.server))
            .header("code", self.player.get_code())
    }

    async fn run(self) {
        let mut waiting = true;
        loop {
            // Always refresh after a failed request: the server may have applied the move.
            match self.step(&mut waiting).await {
                Ok(true) => return,
                Ok(false) => sleep(Duration::from_millis(750)).await,
                Err(e) => {
                    eprintln!("Bot {}: {e}", self.player.get_id());
                    if e.status()
                        .is_some_and(|s| s.is_client_error() && s != StatusCode::CONFLICT)
                    {
                        return;
                    }
                    waiting = true;
                    sleep(Duration::from_secs(3)).await;
                }
            }
        }
    }

    /// Returns true once the seat is released.
    async fn step(&self, waiting: &mut bool) -> reqwest::Result<bool> {
        let get = |path: &str| {
            self.app
                .http
                .get(format!("{}{path}", self.app.server))
                .header("code", self.player.get_code())
        };
        if *waiting {
            let me: MeResponse = json(get("/player/me")).await?;
            if !me.player.is_in_game() {
                return Ok(me.player.is_free());
            }
            *waiting = false;
        }
        let view: GameView = json(get("/game/me")).await?;
        if view.winner.is_some() {
            self.post("/game/leave").send().await?.error_for_status()?;
            return Ok(true);
        }
        let request = match decide(&view, self.player.get_id(), &self.strategy) {
            Action::Wait => return Ok(false),
            Action::Draw => self.post("/game/draw"),
            Action::Play(play) => self.post("/game/play").json(&play),
        };
        request.send().await?.error_for_status()?;
        Ok(false)
    }
}
