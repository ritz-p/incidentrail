# Streaming CLI

```sh
incidentrail sort logs/ --chunk-events 5000 --temp-dir scratch -o ordered.ndjson
incidentrail tail application.jsonl --from-start --limit 100
```

Both commands accept `--config` and always mask before emitting. Sort reads the same formats as analyze, including gzip. It creates a new normalized JSON Lines file containing all parsed records, ordered by UTC and original input ordinal. Unknown times sort last. Diagnostics and counts go to stderr. Status 3 signals rejected rows or an empty result. Files are never overwritten.

Runs are flushed at the event limit or an estimated 16 MiB and merged 16 at a time in a private temporary directory. Allow disk space for two copies of the normalized data. Memory for aliases, distinct resources, paths and run names still depends on cardinality. JSON documents retain the 16 MiB input limit. This command exports a full stream. Interactive HTML reports retain their detail cap.

Tail follows one uncompressed local file from EOF by default. Use `--from-start` to replay it. Each completed UTF-8 line is parsed independently (text, JSONL, ALB, custom parser), with a 1 MiB line limit. No multiline CSV or stack stitching. Line numbers count from the start of the observed segment. Polling defaults to 250 ms. In-place truncation resets the cursor when observed. Reopen after rename-based rotation. Stop with Ctrl+C or set `--limit`.
