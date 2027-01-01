<!-- of: b145f4a5 -->
# Vývojářské prostředí jako zbraň

*[English](TALK.md)*

**Případová studie nástroje `weapon`: jak se z „usnadnění pro vývojáře“ stane
platforma pro fázi po průniku, která staví na tom, co na stroji už je, a jak se tomu bránit.**

> Osnova přednášky pro kurz CEH nebo pro vystoupení ve stylu DEFCON.
> Rozsah: výzkum a předvedení na **vlastních strojích přednášejícího a v laboratoři
> se svolením**. Nic zde nemíří na člověka ani na systém, který vám nepatří nebo
> k jehož testování nemáte výslovné oprávnění. Každý odkaz na ATT&CK je na úrovni
> techniky, pro detekci a obranu.

---

## 0. Stručně pro programový výbor

`weapon` je malý nástroj čistě v Rustu, který zapíše spustitelné schopnosti, jež ve
vývojářském prostředí rozpozná (recepty `just`, binárky Cargo, skripty, připojené servery
MCP), a nabídne je přes MCP, API popsané v OpenAPI/Swagger a příkazovou řádku, složené
pomocí pipeline v Rhai. Spouští také několik nainstalovaných programů, třeba nmap, a skenuje jen to, co
povoluje soubor zakázky. Vznikl jako vrstva pro *pohodlí* agenta s umělou inteligencí.

Přednáška na něm ukazuje obecnější tezi: **vývojářský stroj
je dnes plnohodnotný cíl útoku a vzor „orchestrace agentů“
mění ruční fázi po průniku v automatizovanou, tichou a škálovatelnou
pipeline.** Potom se podíváme z druhé strany: jaká telemetrie to zachytí a co
musí „bezpečné ve výchozím stavu“ doopravdy znamenat.

---

## 1. Teze

Tři věci, z nichž každá je sama o sobě stará:

1. **Používat, co na stroji už je (LOTL).** Vystačit s nástroji, které tam jsou.
2. **Jednotný řídicí kanál (C2).** Jedno rozhraní, které akce vypíše i spustí.
3. **Automatizace a orchestrace.** Spouštění ze skriptu, bez zásahu člověka.

`weapon` spojuje všechny tři nad *vývojářským* prostředím a nové je to,
že **orchestruje se přes server MCP**: agent s umělou inteligencí tak může
řídit celou fázi po průniku přes jediné, dobře zdokumentované API.
Smyslem přednášky není „nový exploit“, ale to, že „ekonomika a rychlost
fáze po získání přístupu se právě změnily“.

---

## 2. Proč je vývojářský stroj cenný cíl

Vývojářský notebook bývá málokdy cílem; je to **odrazový můstek**. Běžně obsahuje, v
otevřené podobě nebo jeden recept `just` daleko:

- přihlašovací údaje k nasazení (cloudové nástroje už přihlášené: `gcloud`, `aws`, `az`),
- tokeny CI/CD a kontexty `kubectl`,
- skripty pro migrace a správu databází,
- konfiguraci SSH a klíče k dalším strojům,
- přihlašovací údaje k registrům balíčků a k podepisování.

Recepty a skripty, díky kterým je vývojář produktivní, jsou z pohledu útočníka
**předem napsaná mapa dalšího postupu sítí**. `weapon` tu mapu jen přečte a
vydá ji jediným voláním.

---

## 3. Nástroj jako architektura

```
         workspace + submodules
      ┌───────────┬───────────┬──────────┐
      │ just      │ cargo     │ scripts  │
      │ recipes   │ binaries  │          │
      └─────┬─────┴─────┬─────┴────┬─────┘
            └───────────┼──────────┘
                        ▼
              discovery (read-only)        ── parses files, never executes
                        ▼
              capability registry          ── id, kind, source, tags, danger
                        ▼
        ┌───────────────┼────────────────┐
        ▼               ▼                 ▼
   CLI            MCP (stdio)      HTTP / OpenAPI / Swagger
        └───────────────┼────────────────┘
                        ▼
                  Rhai pipelines           ── compose capabilities
                        ▼
                   audit log (JSONL)        ── every invoke, exec, call, arsenal run, flow, refusal
                        ╎
                        ╌╌▶ federated MCP (masscan, waveglass, majordomus)
                        ╌╌▶ libraries, WebAssembly (algoglyph, waveglass's survey)
```

**Druhy schopností:** `just_recipe`, `cargo_bin`, `script`, `rhai_pipeline`,
`plugin` (nativní `.so`/`.dll`/`.dylib` přes stabilní rozhraní C), `mcp_server` (připojený;
jeho nástroje se volají přes `call` a `scan` a dva jeho skeny spojí `compare`). Příkaz shellu schopností není; je to samostatné
volání `exec`.

**Režimy (celý bezpečnostní model ve třech přepínačích):**

| Režim | Výchozí stav | Význam |
| --- | --- | --- |
| `introspect` | zapnuto | zjistit, vypsat a popsat schopnosti, vidět připojené servery a zakázku; ve vypnutém stavu se odmítá |
| `orchestrate` | zapnuto | spouštět schopnosti, Rhai a arzenál; ptát se knihovny; spolu s `introspect` vše s připojeným serverem |
| `exec` | **vypnuto** | libovolný shell; navíc vyžaduje token o nejméně 32 znacích |

Čtvrtý přepínač vzešel z auditu v §6: `elevated` (vypnuto) povoluje schopnosti označené `High`,
ty z nativních pluginů, aktivní program arzenálu nmap a každý recept nebo skript, v jehož textu je
podezřelý příkaz, třeba `git push` nebo `sudo`.

Kontrola exec (`execAllowed = modes.exec && token != ""`) je dokázaná na modelu v Leanu 4 a
má jednotkové testy v `config.rs`. Totéž platí pro rozsah skenu, adresy, které zbudou po výjimkách, stroje, které
flow předává dál, meze reakcí a odmítnutí cizích webových stránek; každé má testy vedle svého kódu.

---

## 4. Pohled útočníka, převedený na MITRE ATT&CK (na úrovni technik)

Ukázka zůstává v laboratoři se svolením; tabulka slouží té části přednášky, která je o **tvorbě
detekcí**.

| ATT&CK | Technika | Jak se tu vzor projevuje |
| --- | --- | --- |
| TA0007 Discovery | T1083 File/Dir Discovery | `discover` projde vývojářský strom |
| | T1518 Software Discovery (sporné) | registr schopností vypisuje recepty, ne nainstalovaný software |
| TA0002 Execution | T1059 Command/Scripting Interpreter | `invoke`, `rhai`, `exec` |
| TA0008 Lateral Movement | T1021 Remote Services | spuštění receptů, které přes `ssh`/`kubectl` sahají na další stroje |
| TA0011 Command & Control | T1071 App-Layer Protocol | MCP/HTTP jako řídicí kanál |
| TA0005 Defense Evasion | LOTL ve stylu T1218 | spouští se legitimní vývojářské nástroje, ne nové binárky |
| TA0010 Exfiltration | T1041 Exfil over C2 | výsledky se vracejí stejným rozhraním MCP/HTTP |

Poučení: **nic z toho nespustí klasickou signaturu „malwaru“.** Část
o obraně je o telemetrii chování a přihlašovacích údajů, ne o hashích.

---

## 5. Nejhorší případ (model hrozby, ne návod)

V přednášce zdůvodňuje opatření; zůstává na úrovni scénáře.

1. **Uchycení** na vývojářském stroji pod běžným uživatelem (ukradený notebook, škodlivá
   závislost, podvržený konfigurační soubor). Root není potřeba.
2. **Okamžitý průzkum bez hluku.** Jedno volání `discover` vrátí celý katalog
   schopností během sekund. Pro EDR to vypadá, jako když si vývojář vypisuje vlastní
   recepty `just`.
3. **Mapa přechodů.** Recepty prozradí cesty k nasazení, databázím, cloudu a SSH: topologii
   organizace viděnou z jednoho notebooku.
4. **Samostatné řízení.** Agent s umělou inteligencí na rozhraní MCP provede fázi, která dřív
   zabrala operátorovi hodiny, přes noc a bez dozoru.
5. **Dopad**: přes recepty, které už nasazují nebo vypisují data, i bez `exec`; libovolný příkaz, když je
   `exec` zapnutý: únik tajemství, přístup do produkce, sabotáž sestavení, a z jednoho stroje na další.

„Nejtemnější“ je *spojení* (hotový průzkum + jednotný kanál + samostatný
agent) do jednoho tichého, rychlého a škálovatelného řetězce, který vypadá jako běžný vývoj.

---

## 6. Zneužití, které plyne z návrhu: když „bezpečné ve výchozím stavu“ neplatí

Nejsilnější část přednášky: audit slibů z vlastního README nástroje
proti jeho kódu, naživo. Podat jako **odpovědné zveřejnění proti vlastnímu projektu.**

Všech pět nálezů je od té doby opravených; tabulka ukazuje stav v době auditu.

| Slib | Skutečnost při auditu | Důsledek |
| --- | --- | --- |
| „Naslouchat na loopbacku je bezpečné“ | HTTP používalo `CorsLayer::permissive()` a `/invoke` + `/rhai` nechtěly přihlášení | Webová stránka v prohlížeči vývojáře mohla řídit běžící `weapon serve` |
| „exec je za tokenem“ | `sh()` v Rhai kontrolovalo jen to, že token je *nastavený*, ne že ho volající zná | `/rhai` se `sh("...")` obešlo token pro exec |
| „Zjišťování jen čte“ | Zjišťování načítalo pluginy pomocí `dlopen` ze složky zkoumaného stromu | Při zjišťování, které mělo „jen číst“, se spouštěl nativní kód pluginů |
| „Úroveň `danger` volajícího varuje“ | Pole existovalo, nic ho nevynucovalo a každý recept byl `Medium` | Ničivý recept vypadal jako každý jiný |
| „Všechno se zapisuje do auditu“ | Odmítnuté pokusy o exec se nezapisovaly; neúspěšný zápis nic nezastavil | Zkoušení nezanechalo stopu |

Meze říct nahlas: označení pomáhá operátorovi a není to hranice; recept je `High` kvůli podezřelým příkazům ve svém textu a v souborech,
které spouští, nebo kvůli tomu, čemu v nich weapon nerozumí; program, který recept spustí z pracovního stromu, se uvede jako
kód, který nikdo nečetl, a recept zůstane `Medium`; text bez podezřelého příkazu nedokazuje, že neuškodí; úspěšné čtení vlastních seznamů weaponu
nezanechá řádek; proces téhož uživatele může přečíst místní token; opravy mají testy; odmítnutí
cizích stránek, určení nebezpečí a pravidlo o řetězu jsou navíc dokázané na modelech.

Poučení pro publikum: bezpečnostní model vyjádřený jako *výchozí hodnoty a próza*
se rozpadá; musí se *vynucovat a testovat*, jinak další přispěvatel dveře
znovu otevře. (Ukážeme, že útok na opraveném stromu selže, viz §8.)

---

## 7. Obrana: detekce a opatření

**Detekce**
- Znát běžný provoz vývojářských nástrojů; hlásit spuštění `just`/`cargo`/skriptu, jehož
  **rodičem je síťová služba nebo prostředník MCP/stdio**, a ne shell či IDE. Odpovídají tomu i hooky a
  programy `node`: v našem měření 5 z 10 běžných podmínek.
- Brát auditní JSONL jako telemetrii: odesílat ho, hlásit `exec` a `rhai.sh`, série záznamů
  `refused` a spouštění mimo pracovní dobu. Úspěšné `discover` řádek nezapíše.
- Návnady na přístup k přihlašovacím údajům: falešný token k nasazení v receptu, který při použití někoho vzbudí.
- Odchozí provoz: nečekaná místní služba, která na vývojářském stroji odpovídá na MCP/HTTP.

**Opatření („bezpečné ve výchozím stavu“, které opravdu drží)**
- `exec` vypnutý + token předaný jinou cestou; **token vynucený podle hodnoty na každé cestě, i uvnitř
  `sh()`** (hotovo).
- Zrušit benevolentní CORS; jen stejný původ; naslouchat na loopbacku a i tam žádat místní
  token pro cokoli víc než čtení (hotovo).
- Zjišťování nespustí nic: plugin zná ze souboru vedle jeho knihovny. Tu otevře jen volání v režimu
  elevated, a to ze složky mimo strom, kterou jmenuje operátor (hotovo).
- Zapisovat *odmítnutí* a při neúspěšném zápisu auditu nespustit `invoke` ani `exec` (hotovo).
- Vynucovat `danger`: vysoce nebezpečné schopnosti vyžadují režim elevated a podezřelý příkaz v textu
  receptu z něj takovou schopnost dělá (hotovo). Potvrzení každého volání postavené není.

---

## 8. Plán živé ukázky (jen vlastní laboratoř)

Dva virtuální stroje, které vám patří, jedna binárka. Všechno vymezené, nic ven.

1. **Průzkum.** `weapon --root ~/lab discover` → ukázat katalog schopností.
2. **Mapa přechodů.** Upozornit na recepty pro nasazení a SSH, které katalog odhalil.
3. **Obchvat.** Na sestavení 6ee5b8b, commitu před opravou, se zapnutým `exec` a nastaveným tokenem ukázat,
   jak `/rhai` + `sh()` obejde token pro exec
   (§6, řádek 2).
4. **Pohled obrany.** Sledovat konec auditního logu. Sondu pro bpftrace ukázat, až se vyzkouší na
   virtuálním stroji laboratoře: zatím spuštěná nebyla a může přehlédnout volání přes servery.
5. **Odpovědné zveřejnění naživo.** Přepnout na opravené sestavení (cizí původ se odmítá, místní token na
   `/invoke` + `/rhai`, token pro exec se kontroluje v `sh()`), zopakovat krok 3 a ukázat, že teď selže a že
   každý odmítnutý pokus je v logu. Spustit testy na pódiu.

Vedle slidů se předává změna, která uzavírá nálezy z §6, jako
ukázka toho, „jak vypadá dobrá oprava“.

---

## 8b. Temný scénář a proč jsou kontroly věcí architektury

Útočnou polovinu uzavřít scénářem ztráty kontroly (PAPER §5.2), výslovně
hypotetickým: samostatný weapon, který se dostane do neoprávněných rukou nebo
přežije své kontroly oprávnění → nerovnost v informacích → škody na
nezúčastněných lidech → mezera v odpovědnosti, kdy operátor nedokáže zpětně zjistit,
*proč* systém jednal → právní a forenzní následky pro autora. Opravdu temný
není osamělý génius v temné místnosti, ale **schopný systém, který jedná rychleji, než na něj
lidé stačí dohlížet, zaměňuje pravděpodobnost za důkaz a má nevratné následky
pro lidi.**

Závěrečný slide: kontroly, které musí být *architektura, ne slib*:
vynucené oprávnění, izolace, auditní stopa, schválení rizikových
operací člověkem a okamžité zastavení (kill switch), každá spojená s mechanismem a
s nálezy z §6 (PAPER §7.4). To je most od „působivé útočné ukázky“ k otázce,
„proč pojistkám věřit“: jsou zabudované v cestě, otestované
proti porušení a pozorovatelné, jinak se nepočítají. Kill switch a potvrzení
každého rizikového volání zatím postavené nejsou.

## 9. Co si odnést

- Vývojářské prostředí je cíl útoku; jeho recepty jsou mapa dalšího
  postupu sítí.
- Nejhorší selhání je ztráta kontroly, ne chytrý exploit: samostatnost nesmí
  nikdy předběhnout vynucené oprávnění, izolaci, audit, schválení člověkem a kill switch,
  a to jako architekturu, ne jako slib autora.
- „Orchestrace agentů“ je svou stavbou automatizované C2 pro
  fázi po získání přístupu; nová je rychlost a samostatnost, ne exploit.
- Bezpečnostní model, který žije ve výchozích hodnotách a v próze README, zastará. Vynucujte ho v
  kódu, dokazujte ho (Lean, testy) a zapisujte odmítnutí.
- Tentýž nástroj, který usnadňuje útok, usnadňuje i *ukázku obrany*:
  auditní log je zároveň stopa po zbrani a telemetrie obránce.

---

## 10. Co zbývá udělat pro repozitář přednášky

- [ ] Spustit sondu pro bpftrace a pravidla auditd z `demo/detect/` na Linuxu a část pro Sysmon s jiným
      prostředníkem na Windows, protože weapon potřebuje unixový systém.
- [ ] Dva jednorázové virtuální stroje na pódium; složku laboratoře vytvoří `demo/gen-lab.sh`.
- [ ] Slidy z této osnovy.
