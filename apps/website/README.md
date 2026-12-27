# The website

What it has to do is in `PRD.md`. How to run, check and photograph it is in `.claude/skills/verify/SKILL.md` in the root.

Vercel builds it (project `casecontrol`, root directory `apps/website`): every push to a pull request that changes this
folder gets a preview, and `main` is what https://casecontrol.maximiliankielholz.de shows. It is delivered as files only,
without functions; `vercel.json` holds the headers.
