use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MaintenanceRequest { id: String, tenant_id: String, description: String, open: bool }

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TenantDocument { tenant_id: String, kind: String, verified: bool }

#[derive(Debug, Clone, Serialize, Deserialize)]
struct InspectionReminder { request_id: String, due_days: i32 }

#[derive(Debug, Error)]
enum ServiceError {
    #[error("missing INFRAI_API_KEY")]
    MissingKey,
    #[error("transport: {0}")]
    Transport(#[from] reqwest::Error),
    #[error("infrai {code}: {message}")]
    Infrai { code: String, message: String },
    #[error("invalid response: {0}")]
    Decode(#[from] serde_json::Error),
}

#[derive(Clone)]
struct InfraiClient { http: reqwest::Client, key: String, base_url: String }

#[derive(Deserialize)]
struct Envelope<T> { ok: bool, data: Option<T>, error: Option<ApiError> }
#[derive(Deserialize)]
struct ApiError { code: Option<String>, message: Option<String>, hint: Option<String> }

impl InfraiClient {
    fn from_env() -> Result<Self, ServiceError> {
        let key = std::env::var("INFRAI_API_KEY").map_err(|_| ServiceError::MissingKey)?;
        let base_url="https://api.infrai.cc/v1";
        Ok(Self { http: reqwest::Client::new(), key, base_url: base_url.into() })
    }

    async fn request<T: for<'de> Deserialize<'de>, B: Serialize>(&self, method: reqwest::Method, path: &str, body: Option<&B>, request_id: &str) -> Result<T, ServiceError> {
        let mut delay = 200u64;
        for attempt in 0..4 {
            let mut req = self.http.request(method.clone(), format!("{}{}", self.base_url, path))
                .header("Authorization", format!("Bearer {}", self.key))
                .header("Idempotency-Key", request_id);
            if let Some(value) = body { req = req.json(value); }
            let response = req.send().await?;
            let status = response.status();
            let retry_after = response.headers().get("Retry-After").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
            let envelope: Envelope<T> = response.json().await?;
            if !envelope.ok {
                let error = envelope.error.unwrap_or(ApiError { code: None, message: None, hint: None });
                if status.as_u16() == 429 && attempt < 3 {
                    let wait = retry_after.map(std::time::Duration::from_secs)
                        .unwrap_or_else(|| std::time::Duration::from_millis(delay));
                    tokio::time::sleep(wait).await;
                    delay *= 2;
                    continue;
                }
                return Err(ServiceError::Infrai { code: error.code.unwrap_or_else(|| status.to_string()), message: error.message.or(error.hint).unwrap_or_else(|| "request rejected".into()) });
            }
            return envelope.data.ok_or_else(|| ServiceError::Infrai { code: "EMPTY_DATA".into(), message: "successful response had no data".into() });
        }
        unreachable!()
    }

    async fn create_cron(&self, task: &str) -> Result<serde_json::Value, ServiceError> {
        #[derive(Serialize)] struct Body<'a> { cron_expr: &'a str, task: &'a str }
        self.request(reqwest::Method::POST, "/cron/create", Some(&Body { cron_expr: "0 * * * *", task }), "property-hourly-cron").await
    }
    async fn publish_reminder(&self, reminder: &InspectionReminder) -> Result<serde_json::Value, ServiceError> {
        #[derive(Serialize)] struct Body<'a> { queue: &'a str, payload: &'a InspectionReminder }
        let queue = std::env::var("PROPERTY_QUEUE").unwrap_or_else(|_| "property-reminders".into());
        self.request(reqwest::Method::POST, "/queue/publish", Some(&Body { queue: &queue, payload: reminder }), "reminder-queue-publish").await
    }
    async fn capture_error(&self, error: &str) -> Result<serde_json::Value, ServiceError> {
        #[derive(Serialize)] struct Body<'a> { exception: &'a str }
        self.request(reqwest::Method::POST, "/errors/capture", Some(&Body { exception: error }), "property-job-error").await
    }
}

fn reminder_for(request: &MaintenanceRequest) -> Option<InspectionReminder> {
    request.open.then(|| InspectionReminder { request_id: request.id.clone(), due_days: 2 })
}

#[tokio::main]
async fn main() -> Result<(), ServiceError> {
    let client = InfraiClient::from_env()?;
    if let Err(error) = run(&client).await {
        if let Err(capture_error) = client.capture_error(&error.to_string()).await {
            eprintln!("failed to capture error: {capture_error}");
        }
        return Err(error);
    }
    Ok(())
}

async fn run(client: &InfraiClient) -> Result<(), ServiceError> {
    let task = std::env::var("PROPERTY_TASK_URL").unwrap_or_else(|_| "https://example.test/property/jobs".into());
    let cron = client.create_cron(&task).await?;
    let request = MaintenanceRequest { id: "mr-104".into(), tenant_id: "tenant-7".into(), description: "leaking faucet".into(), open: true };
    if let Some(reminder) = reminder_for(&request) { client.publish_reminder(&reminder).await?; }
    println!("scheduled property job: {}", cron.get("job_id").and_then(|v| v.as_str()).unwrap_or("created"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn open_request_gets_inspection_reminder() {
        let request = MaintenanceRequest { id: "r1".into(), tenant_id: "t1".into(), description: "boiler".into(), open: true };
        assert_eq!(reminder_for(&request).unwrap().due_days, 2);
        assert!(reminder_for(&MaintenanceRequest { open: false, ..request }).is_none());
    }
}
