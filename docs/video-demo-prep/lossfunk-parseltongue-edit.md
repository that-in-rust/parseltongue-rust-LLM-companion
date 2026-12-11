# Lossfunk residency demo — Parseltongue edit recap

**Edit:** December 11, 2026 · **Talk:** Lossfunk Residency, Batch 09 · **Presenter:** Amul

The finished cut is **`~/Documents/lossfunk-parseltongue-02.mp4`**. It sits beside the unchanged source, **`~/Documents/lossfunk-parseltongue-01.mp4`**. The presentation reference was **`~/Downloads/Readme.html`**. These are local files; the video and slides were not added to this repository or uploaded.

## What the edit does

The cut brings the recording from **7:51.60 to 4:25.50** by removing repeated explanations, setup chatter, and long pauses. It keeps the original narration and webcam footage. The story moves from the limits of source-only navigation to the concrete Rust `alert()` example, then to the compiler-aware graph and when the extra detail matters.

- **Keep the key example visible:** `live` off selects `log_only()`; `live` on selects `page()`. The edit adds that comparison below the original slide rather than covering it. The point is not that text search or Codebase Memory are wrong: they answer different questions. Parseltongue adds which call is selected for the build being inspected.
- **Make the screen easier to follow:** Crop the browser tabs and address bar, keep the presenter and slides, and add an opening card, chapter labels, a chapter progress indicator, and a closing card. The closing card uses the slide deck’s license wording, **MIT OR Apache-2.0**.
- **Keep the narration recognizable:** Shorten dead air, soften audio edges at cuts, and make a small level adjustment. No synthetic narration or music was added.
- **Add optional English captions:** Retime the local transcript to the edited sequence, correct project and tool names using the presentation, and embed the captions as a selectable track rather than covering the slides with burned-in text.

## Chapter map

Times are starts in the exported video, rounded to hundredths of a second.

| Start | Section |
|---|---|
| 0:00.00 | Opening title |
| 0:02.70 | The problem |
| 0:48.67 | A compiler-aware map |
| 1:14.80 | One function, two builds |
| 2:07.73 | From compiler facts to a graph |
| 3:03.50 | When the extra depth matters |
| 4:22.30 | Closing card |

## How it was made and checked

1. Inspected the source streams and sampled the recording with FFmpeg contact sheets and full-size frames. Used FFmpeg silence detection and a local MLX Whisper transcript to locate usable narration and natural cut points. The speech model was downloaded; the recording was processed locally.
2. Used `Readme.html` as the reference for the `alert()` comparison, terminology, and license. Assembled **33 footage segments** plus the opening and closing cards on a 30 fps timeline. Rendered video and cut audio from the same edit points, then embedded the chapter markers and retimed captions.
3. Reviewed exported frames for crop and overlay placement, then decoded the final MP4 end to end with FFmpeg. Verified **7,965 frames**, **4:25.50** decoded duration, and **77 extractable English caption cues**. The export is **1280 × 800**, H.264 video with stereo AAC, and **38.38 MB**. The final file matched the verified render by SHA-256.

This is a shorter edit of the recorded walkthrough, not a new demo or benchmark. It does not add an unfilmed test or claim performance results. For submission, use `lossfunk-parseltongue-02.mp4`; keep `lossfunk-parseltongue-01.mp4` as the source for future revisions.
