use async_trait::async_trait;
use teal_core::error::DeploymentError;

pub struct UpstreamConfig {
    pub app_name: String,
    pub domain: String,
    pub backend_port: u16,
}

#[async_trait]
pub trait Proxy: Send + Sync {
    fn name(&self) -> &'static str;

    async fn configure_upstream(&self, config: &UpstreamConfig) -> Result<(), DeploymentError>;

    async fn remove_upstream(&self, app_name: &str) -> Result<(), DeploymentError>;

    async fn reload(&self) -> Result<(), DeploymentError>;

    async fn validate_config(&self) -> Result<(), DeploymentError>;
}
