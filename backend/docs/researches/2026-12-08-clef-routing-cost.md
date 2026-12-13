---
id: RES-003-CLEF-COST
topic: "Clef cost for every customer question"
status: COMPLETED
created_at: "2026-12-08"
investigator: "Codex (Researcher role)"
target_spec: "SPEC-003 / future SPEC-003b"
---

# Research Spike: Clef Routing Cost

## 1. Executive Summary & Recommendation for Spectre
At the published Clef rate and the recorded test's average input size, one routing call costs approximately THB 0.01 before free allocation. Routing every question is inexpensive at pilot scale. Recommend retaining the owner's D19 scope while specifying safety fallback, known-category reconciliation and usage limits before implementation. No paid plan, spending cap or live call is authorized by this research.

## 2. Research Intent & Live Web Search Queries
Objective: current Clef pricing, free daily capacity and a baht estimate.
- `site.developers.cloudflare.com workers-ai clef pricing neurons input output tokens`
- `USD THB exchange rate December 8 2026`
Opened official model, Workers AI pricing and Workers pricing pages directly after search; verified the Clef row on the pricing page. FX search results varied around 33.85–33.93; use an explicitly rounded budgeting assumption of THB 34/USD, not a bank quote.

## 3. Verified Pricing and Derived Estimates
- [Clef model](https://developers.cloudflare.com/workers-ai/models/clef/): USD 0.24 per million input tokens; output tokens are not charged.
- [Workers AI pricing](https://developers.cloudflare.com/workers-ai/platform/pricing/): Clef 21,818 neurons per million input tokens; 10,000 free neurons daily; USD 0.011 per 1,000 excess neurons on Paid. Free needs a Paid upgrade to exceed allocation; daily reset 00:00 UTC (07:00 Bangkok).
- [Workers pricing](https://developers.cloudflare.com/workers/platform/pricing/): minimum USD 5 per account/month for Paid.
- Local evidence: HANDOFF section 3 records 70,852 input tokens over 58 Clef Thai test questions, or 1,221.586 tokens/call. This includes the tested request, not merely the customer's sentence. No private source files were accessed or copied.

Assume one text-only call per question, the same prompt size, no retries, THB 34/USD, no other use of the daily AI allocation:

`USD/call = (70852 / 58) * 0.24 / 1000000 = 0.00029318069`

`THB/call = USD/call * 34 = 0.00996814`

| Calls | Gross model cost before free allowance |
| --- | --- |
| 1 | THB 0.00997 |
| 1,000 | THB 9.97 |
| 10,000 | THB 99.68 |

Estimated daily free capacity: `10000 / (21818 * (70852 / 58) / 1000000)` ≈ 375 calls. It is a token-based estimate, not a guaranteed request limit. Other AI use, longer prompts and retries reduce it.

For 1,000 calls/day on each of 30 days, Paid estimate: `[5 + 30 * max(0, 1000 * 0.00029318069 - 0.11)] * 34` ≈ THB 357/month, comprising THB 170 base plan and THB 187 excess AI. The base plan is account-wide, not an extra charge if already paid. Excludes taxes, FX/card fees and any separate Workers/D1 overages. This is a projection, not an account billing observation.

## 4. Comparison Against Project Priorities
| Option | Security | Technical debt | Delivery/cost |
| --- | --- | --- | --- |
| Every question through Clef (D19) | Consistent screening attempt; still needs safety outage policy | One path; known metadata conflicts must be resolved | About THB 0.01/call gross |
| Only typed questions through Clef | Predefined input requires its own validation | Two paths; preserves known classification | Saves calls; not selected by owner |

The [router test README](../../../docs/reference/question-router/README.md) reports 95% mode accuracy, 79% category accuracy and 356 ms p50 on 58 questions labelled by Claude. Most category misses involved predefined questions per HANDOFF. These are preliminary local results, not a guarantee of live accuracy or safety. Cost is low; correct interpretation of model output is the larger design concern.

## 5. Security and Remaining Decisions
Manual selection cannot silently bypass a safety stop. Set outage behavior, thresholds, timeout/retry caps and handling of a conflict with known suggestion category before 003b approval. Sending every question does not require letting Clef overwrite known metadata. No cloud targets, inference requests or billing changes were performed.

## 6. References
- Official Clef model, Workers AI pricing and Workers pricing linked above, accessed 2026-12-08.
- Budget recheck on 2026-12-10: [Workers AI pricing](https://developers.cloudflare.com/workers-ai/platform/pricing/) still lists 10,000 free Neurons daily, a 00:00 UTC reset and 21,818 Neurons per million Clef input tokens. At the recorded prompt size, 8,000 and 10,000 Neurons correspond to roughly 300 and 375 calls, respectively. Both estimates vary with prompt size and other usage. The owner selected the 8,000-Neuron feature budget in [D41](../decisions/D41.md).
- [FX reference search result](https://wise.com/us/currency-converter/usd-to-thb-rate/history/08-12-2026): approximately THB 33.86/USD; calculations intentionally use rounded THB 34/USD.
- [D19](../decisions/D19.md), HANDOFF section 3, and the checked-in router test README.
