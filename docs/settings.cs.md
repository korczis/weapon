<!-- of: 0667bb31 -->
# Všechna nastavení

*[English](settings.md)*

Každý klíč, který může `weapon.toml` obsahovat, a co weapon použije, když v něm chybí. Tabulka je odvozená
z typů samotného programu: `just docs` ji obnovuje a test zastaralou odmítne. K čemu který klíč je, stojí
v komentářích souboru [`weapon.example.toml`](../weapon.example.toml), jak se přidává soused,
v dokumentu [federation.md](federation.cs.md) (obojí anglicky).

Klíč, který musí být uvedený, patří do tabulky, kterou smíte vynechat celou, například `[[library]]`.

Velikosti v `[script]` platí pro jednu hodnotu: `script.text_bytes` pro její text a `script.items` pro její
položky, včetně všeho uvnitř. Všechny proměnné skriptu tedy pojmou nejvýš `script.variables` takových
hodnot a stejně tolik navíc každá jeho funkce, která právě běží, nejvýš do hloubky 16. S výchozími hodnotami je to
1 088 MiB textu. K tomu se přičítají hodnoty výrazu, který se právě počítá; jedno volání jich přijme nejvýš
32. Místo těch funkcí Rhai, které vytvoří velkou hodnotu jediným voláním, jako
`replace`, nebo sbírají, co funkce řekne o každé položce, jako `map`, má weapon vlastní: ty znají velikost předem, nebo
měří po každé položce. Nepočítají se jména položek mapy, které skript nastavuje
jednu po druhé, ani hodnoty, které přiváže k ukazateli na funkci pomocí `curry`: ty mohou pojmout víc. Skript,
který některou z těchto mezí překročí, skončí a chyba příslušné nastavení pojmenuje. Hodnota se při každé
změně počítá znovu, takže plnit velmi dlouhý seznam po jedné položce trvá dlouho.

<!-- settings -->
| Nastavení | Když chybí |
| --- | --- |
| `audit_log` | `".weapon/audit.jsonl"` |
| `bind` | `"127.0.0.1:8787"` |
| `danger` | nic |
| `engagement` | nic |
| `exec_token` | nic |
| `federation` | nic |
| `federation.allow` | nic |
| `federation.approved` | nic |
| `federation.command` | nic |
| `federation.contract` | nic |
| `federation.description` | nic |
| `federation.effects` | nic |
| `federation.folder` | nic |
| `federation.name` | musí být uvedené |
| `federation.new_tools` | `"wait"` |
| `federation.pass_env` | nic |
| `federation.passive` | nic |
| `federation.scan.answer.fingerprint` | musí být uvedené |
| `federation.scan.answer.ports` | musí být uvedené |
| `federation.scan.answer.ranges` | musí být uvedené |
| `federation.scan.answer.rate` | musí být uvedené |
| `federation.scan.answer.refusal` | musí být uvedené |
| `federation.scan.answer.steps` | nic |
| `federation.scan.answer.transmits` | musí být uvedené |
| `federation.scan.arguments.exclude` | musí být uvedené |
| `federation.scan.arguments.key` | musí být uvedené |
| `federation.scan.arguments.label` | nic |
| `federation.scan.arguments.offline` | musí být uvedené |
| `federation.scan.arguments.ports` | musí být uvedené |
| `federation.scan.arguments.rate` | musí být uvedené |
| `federation.scan.arguments.seconds` | musí být uvedené |
| `federation.scan.arguments.targets` | musí být uvedené |
| `federation.scan.cancel` | musí být uvedené |
| `federation.scan.cancel_job` | musí být uvedené |
| `federation.scan.events.after` | musí být uvedené |
| `federation.scan.events.cursor` | musí být uvedené |
| `federation.scan.events.data` | musí být uvedené |
| `federation.scan.events.events` | musí být uvedené |
| `federation.scan.events.finished` | musí být uvedené |
| `federation.scan.events.job` | musí být uvedené |
| `federation.scan.events.jobs.after` | musí být uvedené |
| `federation.scan.events.jobs.id` | musí být uvedené |
| `federation.scan.events.jobs.jobs` | musí být uvedené |
| `federation.scan.events.jobs.label` | nic |
| `federation.scan.events.jobs.limit` | musí být uvedené |
| `federation.scan.events.jobs.next` | musí být uvedené |
| `federation.scan.events.jobs.open` | musí být uvedené |
| `federation.scan.events.jobs.page` | musí být uvedené |
| `federation.scan.events.jobs.state` | musí být uvedené |
| `federation.scan.events.jobs.tool` | musí být uvedené |
| `federation.scan.events.kind` | musí být uvedené |
| `federation.scan.events.kinds.progress` | nic |
| `federation.scan.events.kinds.record` | nic |
| `federation.scan.events.kinds.state` | nic |
| `federation.scan.events.limit` | musí být uvedené |
| `federation.scan.events.missed` | musí být uvedené |
| `federation.scan.events.page` | musí být uvedené |
| `federation.scan.events.partial` | nic |
| `federation.scan.events.progress.found` | nic |
| `federation.scan.events.progress.percent` | nic |
| `federation.scan.events.progress.sent` | nic |
| `federation.scan.events.progress.total` | nic |
| `federation.scan.events.reason` | nic |
| `federation.scan.events.state` | nic |
| `federation.scan.events.tool` | musí být uvedené |
| `federation.scan.events.wait` | musí být uvedené |
| `federation.scan.events.wait_ms` | musí být uvedené |
| `federation.scan.job` | musí být uvedené |
| `federation.scan.job_plan` | musí být uvedené |
| `federation.scan.plan` | musí být uvedené |
| `federation.scan.records.banner` | musí být uvedené |
| `federation.scan.records.closed` | musí být uvedené |
| `federation.scan.records.count` | musí být uvedené |
| `federation.scan.records.created` | musí být uvedené |
| `federation.scan.records.done` | musí být uvedené |
| `federation.scan.records.ip` | musí být uvedené |
| `federation.scan.records.job` | musí být uvedené |
| `federation.scan.records.job_tool` | musí být uvedené |
| `federation.scan.records.limit` | musí být uvedené |
| `federation.scan.records.next` | musí být uvedené |
| `federation.scan.records.offset` | musí být uvedené |
| `federation.scan.records.open` | musí být uvedené |
| `federation.scan.records.page` | musí být uvedené |
| `federation.scan.records.port` | musí být uvedené |
| `federation.scan.records.ports` | nic |
| `federation.scan.records.presence` | musí být uvedené |
| `federation.scan.records.proto` | musí být uvedené |
| `federation.scan.records.records` | musí být uvedené |
| `federation.scan.records.service` | musí být uvedené |
| `federation.scan.records.silent` | nic |
| `federation.scan.records.state` | musí být uvedené |
| `federation.scan.records.status` | musí být uvedené |
| `federation.scan.records.steady` | musí být uvedené |
| `federation.scan.records.tool` | musí být uvedené |
| `federation.scan.records.total` | musí být uvedené |
| `federation.scan.records.unanswered` | nic |
| `federation.scan.start` | musí být uvedené |
| `federation.secret_env` | nic |
| `federation.sources` | nic |
| `federation.steps` | nic |
| `federation.steps.ports` | nic |
| `federation.steps.scanner` | musí být uvedené |
| `federation.timeout_seconds` | `60` |
| `federation.token_env` | nic |
| `federation.url` | nic |
| `groups.capability` | musí být uvedené |
| `groups.library` | musí být uvedené |
| `groups.most_edges` | musí být uvedené |
| `groups.most_vertices` | musí být uvedené |
| `intake` | nic |
| `keep_jobs_days` | nic |
| `library` | nic |
| `library.alloc` | nic |
| `library.begin` | nic |
| `library.description` | nic |
| `library.entry` | nic |
| `library.free` | nic |
| `library.fuel` | `2000000000` |
| `library.input` | nic |
| `library.memory_mib` | `256` |
| `library.name` | musí být uvedené |
| `library.output` | nic |
| `library.path` | musí být uvedené |
| `library.run` | nic |
| `library.sha256` | musí být uvedené |
| `live_origins` | nic |
| `local_token` | nic |
| `lookups` | `4` |
| `manager` | nic |
| `manager.allow` | nic |
| `manager.api` | `"https://api.security.microsoft.com"` |
| `manager.client_id` | musí být uvedené |
| `manager.kind` | musí být uvedené |
| `manager.name` | musí být uvedené |
| `manager.script` | nic |
| `manager.secret_env` | musí být uvedené |
| `manager.tenant` | musí být uvedené |
| `max_depth` | `4` |
| `modes.elevated` | `false` |
| `modes.exec` | `false` |
| `modes.introspect` | `true` |
| `modes.orchestrate` | `true` |
| `modules_dir` | `"external"` |
| `plugins_dir` | nic |
| `principal` | nic |
| `principal.for` | nic |
| `principal.id` | musí být uvedené |
| `principal.kind` | musí být uvedené |
| `principal.token_env` | nic |
| `principal.until` | nic |
| `rhai_dir` | `".weapon/scripts"` |
| `root` | `"~/dev"` |
| `script.items` | `100000` |
| `script.operations` | `100000000` |
| `script.reaction_operations` | `1000000` |
| `script.reaction_seconds` | `120` |
| `script.seconds` | `3600` |
| `script.text_bytes` | `1048576` |
| `script.variables` | `64` |
| `witness` | nic |
| `witness.command` | nic |
| `witness.key` | musí být uvedené |
| `witness.name` | musí být uvedené |
<!-- /settings -->
