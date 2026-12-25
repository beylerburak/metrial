use crate::{
    auth::{origin, session},
    core::{Actor, Core, access, shell_access, terminal},
    error::{ApiError, ApiResult},
};
use axum::{
    Extension, Json,
    extract::{
        Path, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::HeaderMap,
    response::Response,
};
pub async fn info(
    State(core): State<Core>,
    Path(id): Path<i64>,
) -> ApiResult<Json<shell_access::Info>> {
    Ok(Json(shell_access::info(&core, id).await?))
}
pub async fn change(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    Json(c): Json<shell_access::Change>,
) -> ApiResult<Json<shell_access::Info>> {
    Ok(Json(shell_access::change(&core, &actor, id, c).await?))
}
pub async fn terminal(
    State(core): State<Core>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<i64>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> ApiResult<Response> {
    // Browsers always send Origin on WebSocket upgrades, and the upgrade is a GET the
    // same-origin middleware lets through: require the panel's own.
    if !origin::has_own_origin(&headers)
        || !matches!(
            actor,
            Actor::User { .. } | Actor::Staff { .. } | Actor::Customer { .. }
        )
    {
        return Err(ApiError::Unauthorized);
    }
    let token = session::token_from_headers(&headers).ok_or(ApiError::Unauthorized)?;
    access::subscription(&core, &actor, id).await?;
    terminal::allowed(&core, id).await?;
    Ok(ws
        .max_message_size(16384)
        .on_upgrade(move |socket| run(core, actor, id, token, socket)))
}
/// Whether an open terminal may go on: its session, the access to the subscription and the
/// plan's shell access, as they are now.
async fn granted(core: &Core, actor: &Actor, id: i64, token: &str) -> bool {
    session::still_acts_as(&core.db, token, actor).await
        && access::subscription(core, actor, id).await.is_ok()
        && terminal::allowed(core, id).await.is_ok()
}
async fn run(core: Core, actor: Actor, id: i64, token: String, mut ws: WebSocket) {
    let Ok(pty) = terminal::open(&core, &actor, id).await else {
        let _ = ws.send(Message::Close(None)).await;
        return;
    };
    let mut buf = [0; 8192];
    let mut idle = std::time::Instant::now();
    let mut check = tokio::time::interval(std::time::Duration::from_secs(2));
    loop {
        tokio::select! {
            out=pty.read(&mut buf)=>match out {Ok(n) if n>0=>{if ws.send(Message::Binary(buf[..n].to_vec().into())).await.is_err(){break;}},_=>break},
            msg=ws.recv()=>match msg {
                Some(Ok(Message::Binary(b)))=>{idle=std::time::Instant::now();if pty.write(&b).await.is_err(){break;}},
                Some(Ok(Message::Text(t)))=>{ #[derive(serde::Deserialize)] struct Size{cols:u16,rows:u16} if let Ok(s)=serde_json::from_str::<Size>(&t){let _=pty.resize(s.cols,s.rows);} },
                Some(Ok(Message::Ping(b)))=>{if ws.send(Message::Pong(b)).await.is_err(){break;}},
                _=>break
            },
            _=check.tick()=>{if idle.elapsed().as_secs()>900 || !granted(&core,&actor,id,&token).await{break;}}
        }
    }
    drop(pty);
    terminal::end(&core, &actor, id).await;
    let _ = ws.send(Message::Close(None)).await;
}
