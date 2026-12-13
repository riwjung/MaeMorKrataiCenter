# Customer reading lifecycle

Intake provides the browser with an intake ID, a bearer and its screening deadline. The browser confirms its category, question type and applicable relationship status with the current presented release generation. Sending the confirm request is the first-draw request. Keep the bearer for later calls. Start, retrieval, expansion and deletion require the bearer as session authority. The reading ID identifies the record.

A typed question can reuse its screening when only the eligible selection changes. A predefined suggestion keeps its reviewed pair. Love uses the current release's labeled relationship statuses. A release switch requires the browser to review the new release's options and confirm again. The deadline stays ten minutes after screening completed. Stale policy or revised suggestion text requires fresh intake. Changing the question also requires fresh intake.

A completed confirmation can be replayed with its original selection and valid bearer while the saved reading is accessible. The ten-minute screening deadline applies before the first draw. A different selection in an authorized replay conflicts with the saved choice.

The first draw records distinct past, present and future cards and their Engine A baseline. Expansion records a fourth distinct card and the ordered follow-up with its conclusion. Advice includes its Engine A target position. The default is the future position. A template can select the past or present position. The saved baseline is returned as originally recorded. A stage with missing required knowledge displays “ข้อมูลสำหรับคำอ่านนี้ยังไม่พร้อม”. An unavailable baseline keeps its three cards and prevents expansion. An unavailable expansion keeps its fourth card and the baseline. Repeated expansion retrieves the saved outcome.

Options use the active release. Saved readings use their pinned release's names, statuses and text. Retrieval, expansion and deletion use existing proof without another Turnstile challenge. Access expires at 30 days after start. Authorized deletion ends access and removes output and calculation trace. Automatic cleanup retries failed removal while access stays closed.

[Approved specification](../../specs/SPEC-003b-customer-reading-api.md) · [Lifecycle architecture](../../architectures/customer-reading-lifecycle.md) · [Engine A evaluation](engine-a-evaluation.md)
