# Personalized reading feasibility · 2026-12-21

[Workers AI structured output](https://developers.cloudflare.com/workers-ai/features/json-mode/) can constrain response shape on supported models. A schema cannot verify meaning. Treat every field as untrusted, enforce a bounded non-streamed response and check verdict alignment with Thai human review before activation.

[Data usage](https://developers.cloudflare.com/workers-ai/platform/data-usage/) distinguishes standard inference from stateful features and third parties. Check current exceptions, account settings, request logging and the exact model terms before use. Propose direct, stateless inference with no tools, gateway logs, external providers or caches.

[Pricing](https://developers.cloudflare.com/workers-ai/platform/pricing/) must be checked for the selected model, input and output caps. D41 and daily rollover govern Clef. A new independent counter cannot prove free capacity on a shared account. Reserve against verified shared headroom or stay disabled. No model trial, live data or spending was authorized for this draft.
