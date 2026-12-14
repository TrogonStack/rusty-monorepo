CREATE TABLE documents (
    id text PRIMARY KEY,
    author_id text NOT NULL,
    status text NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved'))
);

CREATE TABLE outbox (
    id uuid PRIMARY KEY,
    event jsonb NOT NULL CHECK (event ->> 'id' IS NOT DISTINCT FROM id::text),
    created_at timestamptz NOT NULL DEFAULT now(),
    delivered_at timestamptz
);

CREATE INDEX outbox_pending ON outbox (created_at, id) WHERE delivered_at IS NULL;
