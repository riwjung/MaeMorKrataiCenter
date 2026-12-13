---
id: RES-003B-CLEF-DATA
topic: "Workers AI data handling for customer question intake"
status: COMPLETED
created_at: "2026-12-10"
investigator: "Codex (Researcher role)"
target_spec: "SPEC-003b"
---

# Research Spike: Workers AI data handling for SPEC-003b

## 1. Executive Summary & Recommendation for Spectre

Use the client Worker's direct Workers AI binding with the Cloudflare-hosted Clef model. Send the question and the fixed decision schema. Keep session credentials, caller identifiers and reading data out of the inference payload. Treat customer question bodies and model output as transient for project-owned storage under [D39](../decisions/D39.md).

## 2. Research Intent & Live Verification

On 2026-12-10, read Cloudflare's model, binding, data usage and gateway logging pages to verify where inference runs and what can be retained. The evidence is documentation and the checked-in request reference. Runtime verification and any live inference require a separate authorized step.

## 3. Findings

- Cloudflare documents the Clef model as Cloudflare-hosted and available through the Workers AI binding. Its decision input can contain the question as text and a fixed schema. [Clef model](https://developers.cloudflare.com/workers-ai/models/clef/) · [Workers bindings](https://developers.cloudflare.com/workers-ai/configuration/bindings/)
- For standard inference without stateful features, Workers AI states it stops retaining customer content once that content is no longer needed to deliver the response, subject to the documented exceptions. Cloudflare may retain operational metadata and states that it does not use Workers AI customer content to train models. [Workers AI data usage](https://developers.cloudflare.com/workers-ai/platform/data-usage/)
- The gateway can store request and response bodies. The direct binding avoids introducing this project-selected storage path. Application logs and other storage are separate controls. [AI Gateway logging](https://developers.cloudflare.com/ai-gateway/observability/logging/) · [Workers AI data usage](https://developers.cloudflare.com/workers-ai/platform/data-usage/)
- The binding has no local inference simulation. A real binding call from local development still invokes the remote platform. Local development and verification can exercise intake with a stub and synthetic data. [Workers bindings](https://developers.cloudflare.com/workers-ai/configuration/bindings/)

## 4. Options

| Path | Data protection | Operation |
| --- | --- | --- |
| Direct Workers AI binding | Standard inference and application-owned data minimization | One direct model path. Enforce the SPEC-003b usage budget in the application. |
| Workers AI through AI Gateway | Payload logging and caching settings require explicit control | Additional configuration and observability. Gateway limits apply only to gateway traffic. |

## 5. Security & Release Evidence

A pre-release check can inspect the adapter payload for the minimum input, verify absent raw question and response fields in application telemetry, and exercise invalid, unavailable and safety-stop cases with synthetic fixtures. The public notice should accurately describe the Cloudflare processing step and D39's application retention boundary.
