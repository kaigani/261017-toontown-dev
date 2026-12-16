# C7.2b live review harness

Run from this checkout in Git Bash after the diagnostics release build:

```
timeout 530 python source/review-c72b-r1/run.py 3
```

`input.py` is a private copy of the earlier live input harness. Inputs check the foreground window, keys use physical scan codes, and drags use twelve moves. Diagnostic page reads locate controls and inspect what is displayed; they send no DOM input. Runtime projects, credentials and logs are isolated under the ignored `runtime/` directory and removed at closure. Evidence contains compact summaries and selected captures.
