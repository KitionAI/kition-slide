# Roadmap

Open work on Kition Slide, in order, from the feature catalogue (`features.yaml`). Each item names
where its detail lives.

1. **Prove the P0 features end to end:** `slide.agent.ids`, `slide.agent.places`, `slide.agent.premises`: each needs a case that shows it working in the editor and surviving save and reopen before it is `has`. Detail in [gaps.md](gaps.md).
2. **Then the P1 features:** `slide.agent.env`, `slide.arrange.objects`, `slide.charts.edit`, `slide.collab.drafts`, `slide.collab.presence`, `slide.design.themes`, `slide.drawing.objects`, `slide.edit.clipboard`, `slide.editor.input-method`, `slide.file.export`, `slide.file.presentations`, `slide.insert.objects`, `slide.masters.edit`, `slide.media.playback`, `slide.pictures.edit`, `slide.review.comments`, `slide.show.slideshow`, `slide.slides.sections`. Detail in [gaps.md](gaps.md).
3. **Then the P2 features:** `slide.draw.ink-tools`, `slide.review.proofing`. Detail in [gaps.md](gaps.md).
4. **Keep the catalogue complete:** every new engine command joins a feature in `features.yaml` with a case.
