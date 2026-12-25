use crate::support::path::data_path_files;
use std::borrow::Cow;
use testcontainers::core::{ContainerPort, WaitFor};
use testcontainers::runners::AsyncRunner;
use testcontainers::{ContainerAsync, Image};

/// fake-gcs-server, the Google Cloud Storage emulator, with the test releases in a bucket.
pub struct FakeGcsContainer {
    // Kept so the emulator runs until the test ends.
    #[allow(dead_code)]
    pub container: ContainerAsync<FakeGcsImage>,
    pub endpoint: String,
    pub bucket: String,
}

impl FakeGcsContainer {
    pub async fn start() -> Result<Self, Box<dyn std::error::Error + 'static>> {
        let container = FakeGcsImage.start().await?;
        let port = container.get_host_port_ipv4(4443).await?;
        let endpoint = format!("http://127.0.0.1:{port}");
        let bucket = "sample-bucket".to_string();

        let http = reqwest::Client::new();
        http.post(format!("{endpoint}/storage/v1/b"))
            .json(&serde_json::json!({ "name": bucket }))
            .send()
            .await?
            .error_for_status()?;
        for file in data_path_files() {
            let name = file.relative_path.strip_suffix(".zip").unwrap();
            http.post(format!("{endpoint}/upload/storage/v1/b/{bucket}/o"))
                .query(&[("uploadType", "media"), ("name", name)])
                .body(file.read())
                .send()
                .await?
                .error_for_status()?;
        }

        Ok(Self {
            container,
            endpoint,
            bucket,
        })
    }
}

#[derive(Debug)]
pub struct FakeGcsImage;

impl Image for FakeGcsImage {
    fn name(&self) -> &str {
        "fsouza/fake-gcs-server"
    }

    fn tag(&self) -> &str {
        "1.56.1"
    }

    fn ready_conditions(&self) -> Vec<WaitFor> {
        vec![WaitFor::message_on_stderr("server started at")]
    }

    fn expose_ports(&self) -> &[ContainerPort] {
        &[ContainerPort::Tcp(4443)]
    }

    fn cmd(&self) -> impl IntoIterator<Item = impl Into<Cow<'_, str>>> {
        ["-scheme", "http", "-port", "4443", "-backend", "memory"]
    }
}
