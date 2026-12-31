<!-- of: 1204bc28 -->
# Detekce pro vzor, který weapon představuje

*[English](README.md)*

Detekce nezávislé na signaturách, pro použití vývojářského prostředí řízené agentem a stavějící na
tom, co na stroji už je (viz `../../PAPER.md` §7). Nehledají škodlivý
program, protože žádný tu není. Dívají se na to, **kdo spustil** důvěryhodné vývojářské nástroje, a na
vlastní auditní stopu nástroje.

Dvě z nich jsou pravidla v Rhai, která [ukázka](../README.cs.md) vyhodnotí nad zaznamenaným během:

- `parent-name.rhai` — ohlásí spuštění, jehož rodič má jedno ze jmen uvedených ve `weapon-lotl.bt`.
- `refused-calls.rhai` — ohlásí odmítnutý požadavek, když bylo odmítnuto několik z posledních požadavků
  téhož volajícího. Práh je vstup.

Ostatní potřebují jádro nebo Windows, případně žádný záznam nečtou, a ukázka je uvádí jako nevyhodnocené:

- `weapon-lotl.bt` — sonda pro `bpftrace` (Linux), která vypíše každý exec zavolaný
  procesem jménem `weapon`, `node`, `python3` nebo `sh`. Nedívá se na to, co se
  spouští, takže čekejte falešné poplachy: v
  [našem měření](../../docs/experiments/parent-process/README.cs.md) tato jména
  odpovídala všem 5 spuštěním přes weapon a také 5 z 10 ostatních. Měření porovnávalo jména; sama
  sonda spuštěná nebyla a na Linuxu může přehlédnout, co spouštějí servery weaponu.
- `auditd.rules` — pravidla pro linuxový `auditd`: hlídají spouštění vývojářských nástrojů
  a čtení cest s přihlašovacími údaji a s návnadou.
- `sysmon-weapon.xml` — část konfigurace Sysmonu pro Windows, pro totéž
  pravidlo o rodiči a pro síťová spojení `weapon.exe`. Nevidí, že se otevírá
  port. weapon sám dnes potřebuje unixový systém, takže jde o vzor pro podobného prostředníka.
- `audit-alert.rhai` — pipeline weaponu v Rhai, která zapíše počet
  schopností jako výchozí stav. Auditní log nečte; to dělá `refused-calls.rhai`. Žádné zdejší
  pravidlo zatím nehlásí řádky `exec` a `rhai.sh` a `discover` žádný řádek nezapisuje.

Každý zdejší soubor kromě tohoto začíná hlavičkou v komentářích a
`demo/tests/rules.test.mjs` odmítne ten, který ji nemá:

```text
detection: refused-calls            the name of the file
reads: audit-log                    audit-log, capabilities, file-reads, network or process-starts
techniques: T1059                   from ../rules/techniques.json, or none
blind: what it cannot see           one line for each thing
```

Technika v hlavičce říká, k čemu je pravidlo určené. Neříká, že ji pravidlo najde: ukázka
obsahuje krok T1059, který obě pravidla pro tuto techniku nechají bez hlášení.

Všechno jsou výchozí body, které je potřeba přizpůsobit skutečnému prostředí, ne pravidla hotová
k nasazení.
