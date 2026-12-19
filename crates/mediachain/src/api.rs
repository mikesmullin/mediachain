use anyhow::Result;
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use engine::{Engine, Graph};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};
type Error = (StatusCode, String);
struct Job {
    cancel: Arc<AtomicBool>,
    status: &'static str,
    result: Value,
}
impl Job {
    fn view(&self, id: u64) -> Value {
        json!({"id":id,"status":self.status,"result":self.result})
    }
}
type Jobs = Arc<Mutex<BTreeMap<u64, Job>>>;
#[derive(Clone)]
struct Queue {
    jobs: Jobs,
    tx: mpsc::SyncSender<(u64, Graph)>,
}

async fn submit(
    State(queue): State<Queue>,
    headers: HeaderMap,
    Json(graph): Json<Graph>,
) -> Result<Json<Value>, Error> {
    if headers.contains_key("origin") {
        return Err((StatusCode::FORBIDDEN, "local clients only".into()));
    }
    engine::validate(&graph).map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let mut jobs = queue.jobs.lock().unwrap();
    let id = jobs.last_key_value().map_or(1, |(i, _)| i + 1);
    queue
        .tx
        .try_send((id, graph))
        .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "queue unavailable".into()))?;
    jobs.insert(
        id,
        Job {
            status: "queued",
            cancel: Arc::default(),
            result: Value::Null,
        },
    );
    if jobs.len() > 512 {
        jobs.pop_first();
    }
    Ok(Json(json!({"id":id})))
}
async fn list(State(q): State<Queue>) -> Json<Value> {
    Json(Value::Array(
        q.jobs
            .lock()
            .unwrap()
            .iter()
            .map(|(&i, j)| j.view(i))
            .collect(),
    ))
}
async fn status(State(q): State<Queue>, Path(id): Path<u64>) -> Result<Json<Value>, StatusCode> {
    let jobs = q.jobs.lock().unwrap();
    Ok(Json(jobs.get(&id).ok_or(StatusCode::NOT_FOUND)?.view(id)))
}
async fn cancel(State(q): State<Queue>, Path(id): Path<u64>) -> Result<Json<Value>, StatusCode> {
    let mut jobs = q.jobs.lock().unwrap();
    let j = jobs.get_mut(&id).ok_or(StatusCode::NOT_FOUND)?;
    if matches!(j.status, "queued" | "running") {
        j.cancel.store(true, Ordering::Relaxed);
        j.status = "cancelling";
    }
    Ok(Json(j.view(id)))
}
fn execute(jobs: Jobs, rx: mpsc::Receiver<(u64, Graph)>) {
    let mut engine = Engine::default();
    loop {
        let (id, graph) = match rx.recv_timeout(std::time::Duration::from_secs(60)) {
            Ok(job) => job,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                engine = Engine::default();
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        let cancel = {
            let mut jobs = jobs.lock().unwrap();
            let Some(j) = jobs.get_mut(&id) else { continue };
            if j.cancel.load(Ordering::Relaxed) {
                j.status = "cancelled";
                continue;
            }
            j.status = "running";
            j.cancel.clone()
        };
        let result = engine.run(&graph, &cancel);
        let mut jobs = jobs.lock().unwrap();
        let Some(j) = jobs.get_mut(&id) else { continue };
        (j.status, j.result) = match result {
            _ if cancel.load(Ordering::Relaxed) => ("cancelled", Value::Null),
            Ok(report) => ("done", json!(report)),
            Err(e) => ("failed", json!({"error":format!("{e:#}")})),
        };
    }
}
#[tokio::main(worker_threads = 2)]
pub async fn serve(port: u16) -> Result<()> {
    let (tx, rx) = mpsc::sync_channel(32);
    let jobs = Jobs::default();
    let queue = Queue {
        tx,
        jobs: jobs.clone(),
    };
    let app = Router::new()
        .route("/jobs", post(submit).get(list))
        .route("/jobs/{id}", get(status).delete(cancel))
        .route("/jobs/{id}/result", get(status))
        .with_state(queue);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    eprintln!("http://{}", listener.local_addr()?);
    std::thread::spawn(move || execute(jobs, rx));
    axum::serve(listener, app).await?;
    Ok(())
}
