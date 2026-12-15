//! Process currently available work on a dedicated local JetStream server.

use std::env;
use std::io::{self, Write};
use std::process::ExitCode;

use claims_server_example::approval::jetstream::ApprovalStream;
use sqlx::PgPool;

async fn drain() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let database = env::var("CLAIMS_POSTGRES_URL")?;
    let broker = env::var("CLAIMS_NATS_URL")?;
    let pool = PgPool::connect(&database).await?;
    let worker = ApprovalStream::connect(&broker).await?;
    let mut published = 0;
    let mut applied = 0;
    let mut duplicates = 0;
    loop {
        // Consume first so a backlog can drain even when the queue is full.
        let receipt = worker.consume_one(&pool).await?;
        if let Some(event) = &receipt {
            if event.applied {
                applied += 1;
            } else {
                duplicates += 1;
            }
        }
        if worker.publish_one(&pool).await? {
            published += 1;
        } else if receipt.is_none() && !worker.has_pending_deliveries().await? {
            break;
        }
    }
    writeln!(
        io::stdout(),
        "JetStream published={published} applied={applied} duplicates={duplicates}"
    )?;
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    if drain().await.is_err() {
        let _ = writeln!(
            io::stderr(),
            "Approval delivery failed. Check CLAIMS_POSTGRES_URL, CLAIMS_NATS_URL and the database schemas."
        );
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
