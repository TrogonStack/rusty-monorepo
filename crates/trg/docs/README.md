# trg documentation

## Reference

- [Config file reference](reference/config.md)
- [MCP tool search and invocation](reference/mcp-tools.md)
- [AI skills eval](reference/ai-skills-eval.md)
- [Output format](reference/output-format.md)
- [Telemetry](reference/telemetry.md)

## How-to

- [Add an OAuth-protected MCP server](how-to/add-oauth-protected-mcp-server.md)
- [Serve MCP servers from one local gateway](how-to/serve-mcp-servers-from-one-gateway.md)
- [Store MCP OAuth credentials in OpenBao](how-to/use-openbao-as-a-secrets-backend.md)
- [Read a config value from a secrets backend](how-to/read-a-config-value-from-a-secrets-backend.md)
- [Use Google Cloud Secret Manager as a secrets backend](how-to/use-secret-manager-as-a-secrets-backend.md)
- [Mirror a secret into another backend](how-to/mirror-a-secret-into-another-backend.md)
- [Sign git commits with OpenBao Transit](how-to/sign-git-commits-with-openbao-transit.md)
- [Launch a coding agent with `trg exec`](how-to/launch-a-coding-agent-with-trg-exec.md)
- [Run an eval in CI](how-to/run-in-ci.md)
- [Run the current skill only](how-to/run-current-skill-only.md)
- [Run with a skill vs without a skill](how-to/run-with-skill-vs-without-skill.md)
- [Compare with a skill vs a baseline](how-to/compare-with-skill-vs-baseline.md)
- [Compare with a skill vs an older skill](how-to/compare-with-skill-vs-old-skill.md)
- [Run the grade benchmark pipeline](how-to/run-grade-benchmark-pipeline.md)
- [Author an eval suite](how-to/author-an-eval-suite.md)
- [Hillclimb a skill](how-to/hillclimb-a-skill.md)
- [Gate a change on cost and latency](how-to/gate-a-change-on-cost-and-latency.md)
- [Write graders](how-to/write-graders.md)
- [Write mechanical grader scripts](how-to/write-mechanical-grader-scripts.md)
- [Validate graders against human labels](how-to/validate-graders-against-human-labels.md)
- [Check model scaling](how-to/check-model-scaling.md)
- [Export telemetry over OTLP](how-to/export-telemetry-over-otlp.md)
- [Capture GenAI message content](how-to/capture-genai-message-content.md)
- [Forward telemetry into eval harnesses](how-to/forward-telemetry-to-eval-harnesses.md)
- [Replay a report bundle into a telemetry backend](how-to/replay-a-report-bundle.md)
- [Troubleshooting](how-to/troubleshooting.md)

## Explanation

- [Secrets backends](explanation/secrets-backends.md)
- [Eval lifecycle](explanation/eval-lifecycle.md)
- [Divergences from agentskills.io](explanation/divergences-from-agentskills-io.md)
- [Telemetry design](explanation/telemetry-design.md)
