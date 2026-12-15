CREATE TABLE IF NOT EXISTS approval_inbox (
    source text NOT NULL,
    event_id text NOT NULL,
    document_id text NOT NULL,
    actor jsonb NOT NULL,
    PRIMARY KEY (source, event_id)
);

CREATE TABLE IF NOT EXISTS approval_totals (
    document_id text PRIMARY KEY,
    approvals bigint NOT NULL
);
