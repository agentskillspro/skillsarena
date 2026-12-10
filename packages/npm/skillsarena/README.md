# @agentskillspro/skillsarena

**Get your team better at writing agent skills, and find out which of your skills is actually best.**

```sh
npx @agentskillspro/skillsarena serve
```

Open <http://127.0.0.1:8490>. That's the whole arena on your laptop: a daily
challenge, a ladder, head-to-head matches, a coach, and Showdown, where
published skills compete on the same tasks. No account; it runs as just you
until you switch on sign-in.

Set a model to play (the key comes from your environment only):

```sh
export ANTHROPIC_API_KEY=...
SKILLSARENA_LLM=anthropic/claude-opus-5-5 npx @agentskillspro/skillsarena serve
```

Or skip the server and run a skill against a challenge in the terminal:

```sh
# offline, with canned model answers: see what a report looks like
npx @agentskillspro/skillsarena challenge run core/csv-dates --runner fake

# your skill, a real model, and a pass mark for CI
npx @agentskillspro/skillsarena challenge run core/csv-dates \
  --skill .claude/skills/csv-dates --model anthropic/claude-opus-5-5 --min-points 700
```

This package installs a prebuilt native binary for your platform: Linux
(x64, arm64), macOS (x64, arm64) or Windows (x64). You can also install it
with
`curl -fsSL https://github.com/agentskillspro/skillsarena/releases/latest/download/install.sh | sh`,
run it with Docker (`ghcr.io/agentskillspro/skillsarena`), or download it
from the [releases page](https://github.com/agentskillspro/skillsarena/releases).
Set `SKILLSARENA_BINARY` to run a binary you built yourself through this wrapper.

Docs: <https://skillsarena.agentskillspro.com/docs/> · Source: <https://github.com/agentskillspro/skillsarena> · MIT
