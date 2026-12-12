# Custom input and redaction

Pass a TOML file with `--config`. The first suffix match wins. Each non-empty UTF-8 line is matched independently after gzip decoding. A named timestamp capture is required. Use the same names as JSON input, such as `trace_id`, `severity`, `version`, `resource` or `latency_ms`. The parser is a Rust regex and does not execute scripts. A nonmatching record produces a diagnostic with its line number. An explicit `--input-format` overrides the parser.

```toml
mask_keys = ["tenantPin"]
mask_patterns = ['REF-\d+']
[[files]]
suffix = ".pipe"
parser = '^(?P<timestamp>\S+)\|(?P<service>\w+)\|(?P<status>\d+)\|(?P<message>.*)$'
```

Example input `1700000000|orders|503|REF-123 tenantPin=demo`. Key rules cover nested JSON keys and key=value or key:value text, case-insensitively. Use patterns or literal `mask` values for positional secrets, unlabelled copies, values promoted into other fields, and sensitive service names. Patterns replace the entire match. Avoid broad matches that collapse distinct identifiers. Default rules also cover private keys, passphrases and URL credentials. Masking is best effort. Review every export, especially text, numeric fields and custom formats. Never share the private configuration.
