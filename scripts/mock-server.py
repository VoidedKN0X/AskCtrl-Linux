#!/usr/bin/env python3
"""A local stand-in for the providers, for testing AskCtrl without API keys or costs.

  python3 -I scripts/mock-server.py [--port 18765] [--log requests.jsonl] [--delay 0.03]

Binds to 127.0.0.1 only. Speaks, with the exact event types of the real APIs:
  POST /v1/messages          Claude Messages API, stream (message_start, content_block_*, message_delta, ...)
  POST /v1/responses         OpenAI Responses API, stream (response.created, response.output_text.delta, ...)
  POST /v1/chat/completions  Chat Completions, stream (chat.completion.chunk ... [DONE])
  GET  /v1/models            a model list in each provider's shape
Every request body is appended to --log (the key header only as "present"/"missing").

What the last user message says steers the answer:
  "fail 401" / "fail 429" / "fail 529"  an HTTP error in the provider's error shape
  "overload"                            an `error` event in the middle of the stream
  "slow"                                streams slowly (to try Stop)
  "search"                              Claude: a web search with a result and a citation; pause_turn once
  "unverified"                          OpenAI: refuses reasoning summaries (an unverified organisation)
  "markdown"                            a long answer with every kind of Markdown, code, a table and maths
Anything else: a short answer that repeats the question and counts the attachments.
"""
import json, sys, time, argparse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ap = argparse.ArgumentParser()
ap.add_argument("--port", type=int, default=18765)
ap.add_argument("--log", default="")
ap.add_argument("--delay", type=float, default=0.02)
args = ap.parse_args()

MARKDOWN = """# A heading

Some **bold**, *italic*, ~~struck~~ and `inline code` text, with a [link](https://example.org) and maths: $e^{i\\pi} + 1 = 0$.

## Lists

1. First
2. Second
   - nested bullet
   - [x] a done task
3. Third

> A quote that is
> two lines long.

```python
def greet(name):
    # say hello
    return f"Hello, {name}!"  # 42
```

| Model | Input | Output |
|:------|------:|-------:|
| Opus  | $4    | $20    |
| Haiku | $0.10 | $0.50  |

$$
\\sum_{n=1}^{\\infty} \\frac{1}{n^2} = \\frac{\\pi^2}{6}
$$

---

That's all."""


def last_user_text(body, kind):
    msgs = body.get("messages") or body.get("input") or []
    files = 0
    for m in reversed(msgs):
        if m.get("role") != "user":
            continue
        c = m.get("content")
        if isinstance(c, str):
            return c, 0
        text = ""
        for b in c:
            t = b.get("type")
            if t in ("text", "input_text"):
                if b.get("text", "").startswith("<file "):
                    files += 1
                else:
                    text += b.get("text", "")
            elif t in ("image", "document", "input_image", "input_file", "image_url", "file"):
                files += 1
        return text, files
    return "", 0


def answer_for(text, files, model):
    if "markdown" in text.lower():
        return MARKDOWN
    a = f"You said: “{text.strip()[:200]}”. "
    if files:
        a += f"I got {files} attachment{'s' if files != 1 else ''}. "
    a += f"This is the mock {model} answering, with **Markdown** and `code`."
    return a


def chunks(s, n=6):
    words = s.split(" ")
    out = []
    for i in range(0, len(words), n):
        out.append(" ".join(words[i:i + n]) + (" " if i + n < len(words) else ""))
    return out


class H(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *a):
        pass

    def send_json(self, code, obj):
        b = json.dumps(obj).encode()
        self.send_response(code)
        self.send_header("content-type", "application/json")
        self.send_header("content-length", str(len(b)))
        self.end_headers()
        self.wfile.write(b)

    def start_sse(self):
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.send_header("cache-control", "no-cache")
        self.send_header("connection", "close")
        self.end_headers()
        self.close_connection = True

    def ev(self, name, data, delay=None):
        line = (f"event: {name}\n" if name else "") + "data: " + (data if isinstance(data, str) else json.dumps(data)) + "\n\n"
        self.wfile.write(line.encode())
        self.wfile.flush()
        time.sleep(args.delay if delay is None else delay)

    def record(self, body):
        if not args.log:
            return
        key = self.headers.get("x-api-key") or self.headers.get("authorization")
        entry = {"path": self.path, "key": "present" if key else "missing", "anthropic-version": self.headers.get("anthropic-version"),
                 "anthropic-beta": self.headers.get("anthropic-beta"), "body": body}
        with open(args.log, "a") as f:
            f.write(json.dumps(entry) + "\n")

    def do_GET(self):
        if self.path.startswith("/v1/models"):
            if self.headers.get("x-api-key") is not None or self.headers.get("anthropic-version"):
                return self.send_json(200, {"data": [{"type": "model", "id": "claude-opus-5-5", "display_name": "Claude Opus 5.5"},
                                                     {"type": "model", "id": "claude-sonnet-5-5", "display_name": "Claude Sonnet 5.5"},
                                                     {"type": "model", "id": "claude-haiku-5-5", "display_name": "Claude Haiku 5.5"}],
                                            "has_more": False})
            return self.send_json(200, {"object": "list", "data": [{"id": "gpt-6.2-sol", "object": "model"}, {"id": "gpt-6-luna", "object": "model"}, {"id": "llama3.2", "object": "model"}]})
        self.send_json(404, {"error": {"type": "not_found_error", "message": "Not found"}})

    def do_POST(self):
        n = int(self.headers.get("content-length") or 0)
        try:
            body = json.loads(self.rfile.read(n) or b"{}")
        except ValueError:
            return self.send_json(400, {"type": "error", "error": {"type": "invalid_request_error", "message": "Bad JSON"}})
        self.record(body)
        kind = "anthropic" if self.path.startswith("/v1/messages") else "responses" if self.path.startswith("/v1/responses") else "chat"
        text, files = last_user_text(body, kind)
        low = text.lower()
        for code in (401, 429, 529):
            if f"fail {code}" in low:
                if kind == "anthropic":
                    t = {401: "authentication_error", 429: "rate_limit_error", 529: "overloaded_error"}[code]
                    return self.send_json(code, {"type": "error", "error": {"type": t, "message": f"mock {t}"}})
                return self.send_json(code, {"error": {"message": f"mock error {code}", "type": "invalid_request_error", "code": None}})
        if kind == "responses" and "unverified" in low and body.get("reasoning", {}).get("summary"):
            return self.send_json(400, {"error": {"message": "Your organization must be verified to generate reasoning summaries.", "type": "invalid_request_error", "param": "reasoning.summary", "code": "unsupported_value"}})
        model = body.get("model", "mock")
        delay = 1.2 if "slow" in low else None
        answer = answer_for(text, files, model)
        if kind == "anthropic":
            self.anthropic(body, answer, low, model, delay)
        elif kind == "responses":
            self.openai_responses(body, answer, low, model, delay)
        else:
            self.chat(body, answer, low, model, delay)

    def anthropic(self, body, answer, low, model, delay):
        self.start_sse()
        continuing = bool(body.get("messages")) and body["messages"][-1].get("role") == "assistant"
        cached = 120 if body.get("cache_control") and len(body.get("messages", [])) > 1 else 0
        self.ev("message_start", {"type": "message_start", "message": {"id": "msg_mock", "type": "message", "role": "assistant", "model": model, "content": [], "stop_reason": None, "stop_sequence": None,
                                                                         "usage": {"input_tokens": 30, "cache_creation_input_tokens": 40 if body.get("cache_control") else 0, "cache_read_input_tokens": cached, "output_tokens": 1}}})
        self.ev("ping", {"type": "ping"})
        idx = 0
        thinking = body.get("thinking", {})
        if thinking.get("display") == "summarized" or thinking.get("type") == "enabled":
            self.ev("content_block_start", {"type": "content_block_start", "index": idx, "content_block": {"type": "thinking", "thinking": "", "signature": ""}})
            for part in ["The user wants an answer. ", "I'll keep it short ", "and clear."]:
                self.ev("content_block_delta", {"type": "content_block_delta", "index": idx, "delta": {"type": "thinking_delta", "thinking": part}}, delay)
            self.ev("content_block_delta", {"type": "content_block_delta", "index": idx, "delta": {"type": "signature_delta", "signature": "mocksig"}})
            self.ev("content_block_stop", {"type": "content_block_stop", "index": idx})
            idx += 1
        searching = "search" in low and body.get("tools")
        if searching and not continuing:
            self.ev("content_block_start", {"type": "content_block_start", "index": idx, "content_block": {"type": "server_tool_use", "id": "srvtoolu_mock", "name": "web_search", "input": {}}})
            self.ev("content_block_delta", {"type": "content_block_delta", "index": idx, "delta": {"type": "input_json_delta", "partial_json": "{\"query\": \"askctrl"}})
            self.ev("content_block_delta", {"type": "content_block_delta", "index": idx, "delta": {"type": "input_json_delta", "partial_json": " mock\"}"}})
            self.ev("content_block_stop", {"type": "content_block_stop", "index": idx})
            idx += 1
            self.ev("content_block_start", {"type": "content_block_start", "index": idx, "content_block": {"type": "web_search_tool_result", "tool_use_id": "srvtoolu_mock", "content": [
                {"type": "web_search_result", "title": "Example Domain", "url": "https://example.com/", "encrypted_content": "e", "page_age": None}]}})
            self.ev("content_block_stop", {"type": "content_block_stop", "index": idx})
            self.ev("message_delta", {"type": "message_delta", "delta": {"stop_reason": "pause_turn", "stop_sequence": None}, "usage": {"output_tokens": 20, "server_tool_use": {"web_search_requests": 1}}})
            self.ev("message_stop", {"type": "message_stop"})
            return
        self.ev("content_block_start", {"type": "content_block_start", "index": idx, "content_block": {"type": "text", "text": ""}})
        parts = chunks(answer)
        for i, part in enumerate(parts):
            if "overload" in low and i == 2:
                self.ev("error", {"type": "error", "error": {"type": "overloaded_error", "message": "Overloaded"}})
                return
            self.ev("content_block_delta", {"type": "content_block_delta", "index": idx, "delta": {"type": "text_delta", "text": part}}, delay)
        if searching:
            self.ev("content_block_delta", {"type": "content_block_delta", "index": idx, "delta": {"type": "citations_delta", "citation": {"type": "web_search_result_location", "cited_text": "Example Domain", "url": "https://example.com/", "title": "Example Domain", "encrypted_index": "x"}}})
        self.ev("content_block_stop", {"type": "content_block_stop", "index": idx})
        stop = "max_tokens" if body.get("max_tokens", 1000) < 20 else "end_turn"
        self.ev("message_delta", {"type": "message_delta", "delta": {"stop_reason": stop, "stop_sequence": None}, "usage": {"output_tokens": len(answer.split()) + 12}})
        self.ev("message_stop", {"type": "message_stop"})

    def openai_responses(self, body, answer, low, model, delay):
        self.start_sse()
        seq = iter(range(1000))
        rid = "resp_mock"
        self.ev("response.created", {"type": "response.created", "sequence_number": next(seq), "response": {"id": rid, "object": "response", "status": "in_progress", "model": model, "output": []}})
        self.ev("response.in_progress", {"type": "response.in_progress", "sequence_number": next(seq), "response": {"id": rid, "object": "response", "status": "in_progress"}})
        oi = 0
        if body.get("reasoning", {}).get("summary"):
            self.ev("response.output_item.added", {"type": "response.output_item.added", "sequence_number": next(seq), "output_index": oi, "item": {"id": "rs_mock", "type": "reasoning", "summary": []}})
            self.ev("response.reasoning_summary_part.added", {"type": "response.reasoning_summary_part.added", "sequence_number": next(seq), "item_id": "rs_mock", "output_index": oi, "summary_index": 0, "part": {"type": "summary_text", "text": ""}})
            for part in ["**Planning** ", "a short reply."]:
                self.ev("response.reasoning_summary_text.delta", {"type": "response.reasoning_summary_text.delta", "sequence_number": next(seq), "item_id": "rs_mock", "output_index": oi, "summary_index": 0, "delta": part}, delay)
            self.ev("response.output_item.done", {"type": "response.output_item.done", "sequence_number": next(seq), "output_index": oi, "item": {"id": "rs_mock", "type": "reasoning", "summary": []}})
            oi += 1
        if "search" in low and body.get("tools"):
            self.ev("response.output_item.added", {"type": "response.output_item.added", "sequence_number": next(seq), "output_index": oi, "item": {"id": "ws_mock", "type": "web_search_call", "status": "in_progress"}})
            self.ev("response.web_search_call.in_progress", {"type": "response.web_search_call.in_progress", "sequence_number": next(seq), "output_index": oi, "item_id": "ws_mock"})
            self.ev("response.web_search_call.searching", {"type": "response.web_search_call.searching", "sequence_number": next(seq), "output_index": oi, "item_id": "ws_mock"})
            self.ev("response.web_search_call.completed", {"type": "response.web_search_call.completed", "sequence_number": next(seq), "output_index": oi, "item_id": "ws_mock"})
            self.ev("response.output_item.done", {"type": "response.output_item.done", "sequence_number": next(seq), "output_index": oi, "item": {"id": "ws_mock", "type": "web_search_call", "status": "completed", "action": {"type": "search", "query": "askctrl mock"}}})
            oi += 1
        self.ev("response.output_item.added", {"type": "response.output_item.added", "sequence_number": next(seq), "output_index": oi, "item": {"id": "msg_mock", "type": "message", "status": "in_progress", "role": "assistant", "content": []}})
        self.ev("response.content_part.added", {"type": "response.content_part.added", "sequence_number": next(seq), "item_id": "msg_mock", "output_index": oi, "content_index": 0, "part": {"type": "output_text", "text": "", "annotations": []}})
        for i, part in enumerate(chunks(answer)):
            if "overload" in low and i == 2:
                self.ev("error", {"type": "error", "sequence_number": next(seq), "code": "server_error", "message": "The server had an error", "param": None})
                return
            self.ev("response.output_text.delta", {"type": "response.output_text.delta", "sequence_number": next(seq), "item_id": "msg_mock", "output_index": oi, "content_index": 0, "delta": part}, delay)
        if "search" in low and body.get("tools"):
            self.ev("response.output_text.annotation.added", {"type": "response.output_text.annotation.added", "sequence_number": next(seq), "item_id": "msg_mock", "output_index": oi, "content_index": 0, "annotation_index": 0,
                                                              "annotation": {"type": "url_citation", "start_index": 0, "end_index": 5, "url": "https://example.com/", "title": "Example Domain"}})
        self.ev("response.output_text.done", {"type": "response.output_text.done", "sequence_number": next(seq), "item_id": "msg_mock", "output_index": oi, "content_index": 0, "text": answer})
        self.ev("response.completed", {"type": "response.completed", "sequence_number": next(seq), "response": {"id": rid, "object": "response", "status": "completed", "model": model,
                                                                                                        "usage": {"input_tokens": 50, "input_tokens_details": {"cached_tokens": 10}, "output_tokens": len(answer.split()) + 9, "output_tokens_details": {"reasoning_tokens": 9}, "total_tokens": 70}}})

    def chat(self, body, answer, low, model, delay):
        self.start_sse()
        base = {"id": "chatcmpl-mock", "object": "chat.completion.chunk", "created": int(time.time()), "model": model}
        self.ev("", {**base, "choices": [{"index": 0, "delta": {"role": "assistant", "content": ""}, "finish_reason": None}]})
        self.ev("", {**base, "choices": [{"index": 0, "delta": {"reasoning_content": "Thinking locally..."}, "finish_reason": None}]})
        for i, part in enumerate(chunks(answer)):
            if "overload" in low and i == 2:
                self.ev("", {"error": {"message": "model overloaded", "type": "server_error", "code": 503}})
                return
            self.ev("", {**base, "choices": [{"index": 0, "delta": {"content": part}, "finish_reason": None}]}, delay)
        self.ev("", {**base, "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]})
        if body.get("stream_options", {}).get("include_usage"):
            self.ev("", {**base, "choices": [], "usage": {"prompt_tokens": 40, "completion_tokens": len(answer.split()), "total_tokens": 40 + len(answer.split())}})
        self.ev("", "[DONE]")


srv = ThreadingHTTPServer(("127.0.0.1", args.port), H)
print(f"mock listening on 127.0.0.1:{args.port}", flush=True)
try:
    srv.serve_forever()
except KeyboardInterrupt:
    pass
