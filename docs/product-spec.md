# ShotHarbor Product Specification

## Positioning

ShotHarbor is a lightweight, local-first semantic search tool for image and
video media libraries.

Core promise:

> Describe a visual moment in natural language and jump to the matching file
> and video time range.

It is designed as a focused Windows-first alternative to heavier
Python/web-based media search stacks, with an explicit path toward VJ and
NLE handoff.

## Target users

- VJs looking for loops, stage visuals, and recurring motifs.
- Video editors searching B-roll across large local libraries.
- Event production teams with long recordings and stock footage.
- Creators who want semantic media search without cloud upload.

## First-milestone acceptance criteria

1. Recursively discover supported image and video files.
2. Probe video duration and split it into configurable time windows.
3. Extract one representative frame per window.
4. Embed image windows and text queries with a recorded CLIP model ID.
5. Persist assets, segment ranges, frames, and embedding vectors in SQLite.
6. Search returns file, start time, end time, frame path, and similarity score.
7. Reindexing a path replaces stale segments without mixing old vectors.
8. Model/provider abstractions are testable without downloading real weights.
9. The default CLI language and primary documentation are English.
10. Tests, formatting, Clippy, and dependency auditing pass.

## Non-goals

- Uploading media to a cloud service.
- Exact scene-boundary detection in the first milestone.
- Automatic editing or video generation.
- Running arbitrary downloaded models without an explicit model setting.
- Storing model weights in Git.

## Roadmap

### Milestone 2: Search experience

- Tauri desktop interface with runtime English/Simplified Chinese switching.
- Native folder selection, thumbnail result cards, and opening indexed originals.
- In-app video preview and timestamp seeking.
- Resolume loop handoff and OpenTimelineIO export.
- Saved searches, tags, and per-library exclusions.

### Milestone 3: Better temporal understanding

- Scene-boundary segmentation.
- Multi-frame temporal embeddings.
- Speech and on-screen-text indexing.
- Optional reranking and explainable match labels.

### Milestone 4: Performance

- Vector index for million-segment libraries.
- Incremental file watching and background reindexing.
- Hardware execution-provider selection and benchmarks.

