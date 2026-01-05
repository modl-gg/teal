use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IpcMessage {
    pub id: Uuid,
    pub payload: IpcPayload,
}

impl IpcMessage {
    pub fn request(request: Request) -> Self {
        Self {
            id: Uuid::new_v4(),
            payload: IpcPayload::Request(request),
        }
    }

    pub fn response(id: Uuid, response: Response) -> Self {
        Self {
            id,
            payload: IpcPayload::Response(response),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum IpcPayload {
    Request(Request),
    Response(Response),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", content = "args")]
pub enum Request {
    RegisterApp { config_path: String },
    UnregisterApp { app_name: String },
    GetAppList,
    GetAppStatus { app_name: String },
    Redeploy { app_name: String },
    StartApp { app_name: String },
    StopApp { app_name: String },
    RestartApp { app_name: String },
    ReloadAppConfig { app_name: String },
    Ping,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", content = "data")]
pub enum Response {
    Success(ResponseData),
    Error { code: ErrorCode, message: String },
}

impl Response {
    pub fn success(data: ResponseData) -> Self {
        Response::Success(data)
    }

    pub fn error(code: ErrorCode, message: impl Into<String>) -> Self {
        Response::Error {
            code,
            message: message.into(),
        }
    }

    pub fn ok() -> Self {
        Response::Success(ResponseData::Empty)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ResponseData {
    Empty,
    AppList(Vec<AppStatusInfo>),
    AppStatus(AppStatusInfo),
    DeploymentStarted { deployment_id: Uuid },
    Pong { version: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppStatusInfo {
    pub name: String,
    pub active_color: String,
    pub port: u16,
    pub pid: Option<i32>,
    pub status: String,
    pub restart_count: u32,
    pub uptime: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    AppNotFound,
    AppAlreadyExists,
    InvalidConfig,
    DeploymentInProgress,
    ProcessError,
    InternalError,
}
