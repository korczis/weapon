<!-- of: ba30b09f -->
# Vývojářské prostředí jako zbraň: fáze po průniku řízená agentem jako vzor living off the land

*[English](PAPER.md)*

**Autor.** Tomas Korcak
**Určení.** Práce pro kurz CEH / technické vystoupení ve stylu DEFCON (pracovní článek)
**Artefakt.** `weapon`, zprostředkovatel schopností čistě v Rustu, MIT, <https://github.com/korczis/weaponized>
**Stav.** Pracovní článek k opakovatelné laboratorní ukázce od začátku do konce.

---

## Abstrakt

Ochrana koncových stanic se z velké části ustálila na signaturách, reputaci a hledání anomálií
u *škodlivých binárek*. Vývojářská stanice většinu z toho obchází: je to z podstaty stroj, na kterém je
spouštění libovolného kódu pro sestavení, nasazení a správu běžné, ověřené a očekávané. Představujeme
`weapon`, malý nástroj čistě v Rustu. Zapíše spustitelné schopnosti, které ve vývojářově prostředí rozpozná
(recepty `just`, binární cíle Cargo, skripty a připojené servery Model Context Protocol, MCP), a nabídne je
jediným rozhraním MCP / OpenAPI, na kterém se dají skládat ve vestavěném skriptovacím jazyce Rhai. Spouští
také několik nainstalovaných programů, třeba nmap, a skenuje jen to, co povoluje soubor zakázky. Vznikl jako
vrstva pro pohodlí agenta s umělou inteligencí, který píše kód, je ale i přesnou případovou studií širšího
posunu: fázi průniku *po získání přístupu*, tedy zjišťování, průzkum v okolí přihlašovacích údajů, plánování
laterálního pohybu a jeho provedení, dnes může samostatně řídit agent s jazykovým modelem přes dobře
zdokumentované API, a to jen nástroji, které na stroji už jsou a kterým stroj důvěřuje. Formalizujeme
bezpečnostní model nástroje se třemi režimy a v Leanu 4 dokazujeme jeho bránu pro exec a odchozí bránu
vázanou na rozsah. Potom nástroj podrobíme auditu v duchu odpovědného zveřejnění *proti jeho vlastním
bezpečnostním tvrzením* a nacházíme pět tříd skrytého zneužití. Vzor mapujeme na MITRE ATT&CK na úrovni
technik, uvádíme detekce chování, které nezávisí na signaturách souborů, a na umělé laboratoři na jedno
použití, která nám patří, předvádíme od začátku do konce útočný vzor i auditní stopu, kterou zanechá.
Přínosem není nový exploit. Je jím teze doložená funkčním artefaktem: „bezpečné ve výchozím stavu“ vyjádřené
jen prózou se rozpadá a ekonomika fáze po průniku se mění, když u konzole sedí agent, a ne operátor.

---

## 1. Úvod

Řetězec průniku se obvykle kreslí s těžištěm na začátku: doručení, zneužití zranitelnosti, první uchycení.
Za ním jdou i investice do obrany: filtrování pošty, signatury EDR, opatření proti exploitům. Lidé z praxe
ale vědí, že uchycení bývá málokdy cílem. Na dnešním vývojářském stroji je uchycení **odrazový můstek** ke
všemu, kam vývojář dosáhne: k řízení cloudu přes už přihlášené nástroje příkazové řádky, k systémům CI/CD
přes uložené tokeny, k produkčním databázím přes nástroje pro migrace a k dalším strojům přes konfiguraci
`ssh` napsanou pro pohodlí.

Kód, díky kterému je vývojář produktivní, je z druhé strany předem napsaná mapa laterálního pohybu. Recept
v `justfile` se jménem `deploy-prod` dokumentuje, jak se dostat do produkce, *a zároveň* to umí jediným
příkazem. Skripty v `scripts/` obsahují znalosti organizace o tom, kde jsou cenné systémy a jak s nimi mluvit.

`weapon` vznikl, aby tuto mapu zpřístupnil agentovi, který píše kód: „zjisti všechno, co tu můžu spustit,
a dovol mi to volat přes jedno rozhraní.“ Tento článek bere tentýž artefakt a klade otázku útočníka: **co pro
fázi průniku po získání přístupu znamená jednotný, strojově čitelný zprostředkovatel schopností, který umí
řídit agent, a jak ho odhalit a omezit?**

### 1.1 Přínosy

1. **Model zprostředkovatele schopností**: vývojářské prostředí jako plocha útoku, s konkrétní implementací,
   kterou lze prověřit (§3).
2. **Formální, minimální bezpečnostní model**: tři režimy a jeden invariant spouštění, k tomu odchozí brána
   na úrovni typů, která každý sken přes připojený skener a každý běh nmapu, který spouští sám weapon, drží
   v mezích souboru zakázky, který napsal provozovatel. Recepty, skripty a pasivní programy, které weapon
   spouští, se s ním neporovnávají. Obě rozhodnutí jsou dokázaná na modelu v Leanu 4 a odpovídá jim
   otestovaný kód v Rustu (§4).
3. **Audit vlastního nástroje v duchu odpovědného zveřejnění**, který odhalil pět tříd zneužití plynoucích
   z návrhu. Každá je příkladem obecného selhání „bezpečnost tvrzená ve výchozích hodnotách a v próze místo
   vynucené v kódu“ (§6).
4. **Detekce nezávislé na signaturách** a zpevnění, mapované na ATT&CK (§7).
5. **Opakovatelná a vymezená ukázka od začátku do konce** na umělé laboratoři. Ukazuje útočný vzor i jeho
   auditní stopu a opravy ze zveřejnění nasazuje naživo (§8).

### 1.2 Rozsah a etika

Všechny pokusy běží na strojích a v umělé laboratoři, které patří autorovi. Prostředí pro ukázku se generuje
a **neobsahuje skutečné přihlašovací údaje, skutečné stroje ani data třetích stran**; jeho „tajemství“ jsou
neškodné návnady. Nic v této práci nemíří na žádného člověka ani na systém, k jehož testování autor nemá
oprávnění. Odkazy na ATT&CK slouží k tvorbě detekcí a zůstávají na úrovni technik. Provozní návod, jak se
vyhnout obranám v produkci, záměrně vynecháváme. Podrobněji o tom mluví §10.

---

## 2. Východiska a související práce

**Využívání toho, co na stroji už je (LOTL).** Zneužití legitimních, předem nainstalovaných binárek ke
škodlivým cílům je dobře zdokumentované pro Windows (sbírka „LOLBAS“) i pro Unix („GTFOBins“). `weapon` tuto
myšlenku zobecňuje z jednotlivých binárek na *schopnosti projektu*: recepty, skripty a cíle sestavení, které
si tým napsal pro sebe. Jsou ještě tišší než systémové LOLBins, protože jejich spuštění nejde odlišit od
běžné práce vývojáře.

**Řídicí kanál (C2).** Frameworky, jako jsou otevřené projekty z rodiny agentů pro fázi po průniku, dávají
operátorovi jednotný kanál, kterým napadený stroj prozkoumá a jedná na něm. Rozhraní MCP a HTTP nástroje
`weapon` jsou svou stavbou řídicí kanál C2. Liší se tím, že kanálem je *standardizovaný protokol nástrojů,
který popisuje sám sebe* a je určený agentům s jazykovým modelem.

**Model Context Protocol a automatizace pomocí agentů.** MCP nabízí jazykovému modelu nástroje jako typované
funkce, které si model sám zjistí. Dosavadní bezpečnostní práce o MCP se soustředily na prompt injection a na
příliš široká oprávnění nástrojů. My zkoumáme riziko, které je doplňuje: server MCP, jehož nástroje *jsou*
schopnostmi pro správu stroje, takže agent zvládne fázi po průniku o mnoha krocích bez lidského operátora.

**Dodavatelský řetězec a hrozby pro vývojářské stanice.** Škodlivé závislosti a otrávené vývojářské nástroje
jsou živý problém. `weapon` přichází až po takovém uchycení: předpokládá spuštění kódu pod účtem vývojáře
a zkoumá, co tím získá útočník, který umí prostředí číst.

Naším přínosem vůči těmto pracím je spojení: konkrétní artefakt s formálně popsanými branami, na kterém je
vzor LOTL nad vývojářskými nástroji řízený agentem zřetelný a měřitelný. K tomu přidáváme pozorování
(a nápravu), že nástroje pro pohodlí mívají bezpečnost zapsanou v próze, která se rozpadá.

---

## 3. Návrh systému

### 3.1 Přehled

`weapon` je jedna binárka nad pěti knihovnami: `weapon-core` (registr schopností, připojené servery
a brány), `weapon-arsenal` (nainstalované programy, jako je nmap, a brána před nimi), `weapon-flow` (spouští
je a zastavuje, vede jejich úlohy a předává stroje z jednoho skeneru dalšímu), `weapon-cases` (případ klienta: jeho
podklady, výroky, revize a zpráva) a `weapon-verify` (ověřuje exportovaný případ pro jeho příjemce a od ostatních nepřebírá žádný kód). Má tři vstupní rozhraní,
vrstvu pro skládání v Rhai a auditní log, do kterého se jen připisuje. Obrázek ukazuje registr; arzenál
a připojené servery stojí vedle něj.

```text
        workspace (root) + pinned submodules (external/)
     ┌──────────────┬───────────────┬──────────────┐
     │ justfiles    │ Cargo.toml     │ scripts/bin/ │
     │ (recipes)    │ (bin targets)  │ tools (*.sh) │
     └──────┬───────┴───────┬────────┴──────┬───────┘
            └───────────────┼───────────────┘
                            ▼
                  discovery  (read-only parse)
                            ▼
                  capability registry
            {id, kind, name, source, tags, danger, invocation}
                            ▼
        ┌───────────────────┼────────────────────┐
        ▼                   ▼                     ▼
      CLI             MCP (stdio,            HTTP (axum):
   discover/          JSON-RPC 2.0)          /capabilities /invoke
   list/invoke/       tools                  /rhai /exec … + OpenAPI
   rhai/serve/mcp …                          + Swagger UI
        └───────────────────┼────────────────────┘
                            ▼
                   Rhai engine: list(), count(), invoke(id[,args]),
                   sh(cmd) [exec-gated], operate(name,input),
                   log(msg), print(value)
                            ▼
                   audit log (JSONL, append-only)
                            ╎
                            ╌╌▶ federated MCP endpoints (listed; called through `call` and `scan`)
```

### 3.2 Zjišťování

Zjišťování projde prostředí do nastavitelné hloubky (výchozí je 4) a vynechá složky verzovacích systémů
a sestavení. Podle souboru rozpozná tři zdroje schopností:

- **`justfile`**: z každého receptu, který není přiřazením ani vyhrazeným jménem, se stane `just_recipe`
  s voláním `just --one <name>` ve složce receptu.
- **`Cargo.toml`**: z každé položky `[[bin]]`, nebo ze samotného balíčku, když žádnou nemá a existuje
  `src/main.rs`, se stane `cargo_bin`. Soubory v `src/bin/` se nenajdou.
- **skripty** (`*.sh`, `*.bash`, `*.mjs`, `*.js`) v `scripts/`, `bin/` nebo `tools/`: z každého se stane
  `script`.

K tomu dva další zdroje: pipeline v **Rhai** ve složce skriptů (`rhai_pipeline`, ve výchozím stavu
`.weapon/scripts`) a **nativní pluginy** (`.so`/`.dll`/`.dylib`) se stabilním rozhraním C ABI
(`plugin`), ty jen tehdy, když provozovatel určí složku. Připojené servery MCP se uvádějí jako informativní
schopnosti `mcp_server`.

Tvrzení z návrhu „zjišťování soubory rozebírá, nikdy nic nespouští“ při auditu neplatilo
pro nativní pluginy, které se během průchodu načítaly pomocí `dlopen`. Teď platí: plugin se pozná ze souboru JSON
vedle jeho knihovny a tu otevře jen volání v režimu elevated, a to ze složky, kterou provozovatel určí mimo
procházený strom. Vracíme se k tomu v §6.

Co se našlo, dá se uložit a porovnat. `weapon manifest` dá každé schopnosti otisk SHA-256 toho, co ji určuje:
u skriptu je to jeho soubor a soubory pracovního prostoru, které spouští, u receptu jeho text, parametry, závislosti a nastavení jeho souboru. Stejný strom dá
stejné bajty, ať leží kdekoli. `weapon drift` řekne, co od manifestu přibylo, zmizelo nebo se změnilo. Kdo volá
`invoke`, může pomocí `expect` uvést očekávaný otisk a jiná definice se odmítne. Manifest říká, co nepokrývá, mimo
jiné každý program, který schopnost volá.

### 3.3 Model schopnosti

Každá schopnost má stálý identifikátor `id`, druh `kind`, lidsky čitelné `name` a `description`, cestu ke
zdroji `source`, nepovinný vlastnící `module`, volné štítky `tags`, úroveň `danger`
(`Low`/`Medium`/`High`) s důvody (`why`) a nepovinné `Invocation` (`program`, `args`, `cwd` a `max_extra`, tedy nejvyšší počet
argumentů, které smí volání přidat). Schopnost bez volání je jen popisná a spustit se nedá. Volání nemá ani
pipeline v Rhai; příkazová řádka a oba servery ji spouštějí přes engine. Každou nalezenou schopnost, která je
procesem, spouští jediná funkce, `capability::execute`, kterou jiná knihovna zavolat nemůže. Prostý shell jde přes
`execute_raw` a program arzenálu přes `weapon-flow`.

### 3.4 Rozhraní

Příkazová řádka, server MCP na stdio (JSON-RPC 2.0 oddělené konci řádků) a server HTTP používají tytéž brány
jádra. Oba servery navíc sdílejí jeden `AppState`. Příkazová řádka volá jádro přímo a na hodnotu tokenu pro
exec se provozovatele neptá. Počet nástrojů MCP měří `docs/experiments/agent-reach`. Rozhraní HTTP dodává
ručně sestavený dokument OpenAPI 3.0 a stránku Swagger UI. Sestavení nestahuje žádné soubory, ale stránka
načítá jednu verzi Swagger UI z veřejné CDN a ověřuje ji podle otisku, takže při otevření potřebuje síť.

### 3.5 Skládání (Rhai) a rozšíření (pluginy)

Engine Rhai nabízí `list()`, `count()`, `invoke(id[, args[, expect]])`, `sh(cmd)` (za bránou pro exec),
`operate(name, input)`, `log(msg)` a `print(value)`. Soubor `.rhai` ve složce skriptů se najde jako
schopnost. Příkazová řádka, HTTP a MCP ho volají podle id a `weapon rhai <file>` spustí libovolný soubor.
Nativní pluginy rozšiřují registr bez nového překladu nástroje `weapon`: sdílená knihovna exportuje
`weapon_plugin_abi_version()` a `weapon_plugin_manifest()` (manifest schopností v JSON, uložený také v souboru vedle ní). Právě tato
rozšiřitelnost publikum zajímá: nové schopnosti i nové zdroje zjišťování přibudou bez zásahu do enginu.

---

## 4. Bezpečnostní model, formálně

Model důvěry stojí na třech logických hodnotách a jednom odvozeném predikátu:

| Režim | Výchozí stav | Co povoluje |
| --- | --- | --- |
| `introspect` | zapnuto | zjistit, vypsat a popsat (jen čtení) a každou odpověď, která ukazuje připojený server nebo zakázku: jeho nástroje, volání, sken a jeho plán, úlohy, záznamy, události, porovnání; ve vypnutém stavu se to odmítá na každém rozhraní, i na příkazové řádce a v editoru |
| `orchestrate` | zapnuto | volat nalezené schopnosti; spouštět pipeline v Rhai a programy arzenálu; ptát se knihovny; každou operaci s připojeným serverem a pohled na zakázku, které potřebují i `introspect` |
| `exec` | **vypnuto** | spustit libovolný příkaz shellu |

Čtvrtý přepínač, `elevated` (vypnuto), přibyl po auditu v §6: povoluje volat schopnosti označené `High`.
Jak se nebezpečí určí a co pak přepínač otevře, je modelované v `lean/Weapon/Danger.lean`; že se znak v textu
najde, drží testy.

Brána pro exec je:

```
execAllowed(c) ≜ c.modes.exec ∧ (32 ≤ |c.execToken|)
```

Libovolné spouštění tedy vyžaduje příznak *a zároveň* token o nejméně 32 znacích předaný jinou cestou (nastavený
ve `WEAPON_EXEC_TOKEN`, nebo jako `exec_token` v konfiguraci, která se pak nesmí commitnout).

Invariant zapisujeme v Leanu 4 (`lean/Weapon/Basic.lean`) a dokazujeme:

- `allowed_iff`: `execAllowed c ↔ c.modes.exec ∧ shortest ≤ c.execToken.length`
- `default_exec_off`: výchozí konfigurace exec nikdy nepovolí, ať je token jakýkoli;
- `disabled_exec_stays_off`: když je příznak vypnutý, žádný token exec nezapne;
- `short_token_blocks`: příliš krátký token exec nikdy nezapne;
- `allowed_implies_flag`: z povoleného exec plyne, že je příznak zapnutý;
- `allowed_implies_token`: z povoleného exec plyne, že token je dost dlouhý.

Server odpoví volajícímu za minutu na deset špatných tokenů, a pak volající čeká
(`secret.rs::Tries`). `lean/Weapon/Tries.lean` dokazuje tuto mez i to, že čekání samo skončí.

Implementace v Rustu (`config.rs::exec_allowed`) odpovídá definici v Leanu doslova a jednotkové testy ji
ověřují proti týmž faktům. **Zásadní výhrada, kterou dokládá §6:** věta v Leanu omezuje *predikát*
`execAllowed`. Nedokazuje, že se ho ptá každá cesta ke spuštění, ani že se token porovnává podle hodnoty.
Jedna cesta (`sh()` v Rhai na vzdáleném rozhraní) kontrolovala do opravy F2 jen to, že token existuje.
Vydaný strom tam dnes hodnotu porovnává a ověřuje to test, ne Lean. Je to přesně ten druh rozdílu mezi
modelem a kódem, který mají formální metody odhalit, a tady ho odhalily.

**Druhá formalizovaná kontrola: odchozí brána (ADR 0001 §4).** Brána pro exec hlídá *spuštění příkazu*;
odchozí brána je jediný průchod, který hlídá *vyslání paketu do sítě*. Co dělá připojený nástroj, čte weapon
z kontraktu, který zveřejňuje jeho server. Konfigurace provozovatele může doplnit, co server vynechal, nebo
nástroj posoudit přísněji, nikdy mírněji. Obecná cesta pro volání odmítne každý nástroj, který může sáhnout
na síť. Sken, který spouští sám weapon, běží jen s povolením `Permit`, předaným *hodnotou*: u připojeného
skeneru přes `Hub::scan`, u nmapu přes bránu ve `weapon-arsenal`. Jeho jediný konstruktor posoudí akci podle
zakázky, tedy souboru, který píše provozovatel a který jmenuje konfigurace. Žádný požadavek ho nést nemůže,
takže si žádný volající nepovolí akci sám. Připojeného skeneru se pak weapon zeptá na plán a plánované
adresy, porty a rychlost porovná s povolením. Tím se zavírá cesta zmateného zástupce, při které druhá strana
rozumí cíli jinak. U nmapu píše weapon příkazovou řádku podle povolení; rychlost musí dodržet sám nmap
a weapon ho ukončí, když vyprší jeho čas. Záměr se zapíše před startem, jinak se nic nespustí. Když se úloha
liší od svého plánu, požádá weapon skener o její zrušení, a když se to nepodaří, řekne to. Návrh popisuje
ADR 0003 a `crates/weapon/tests/neighbours.rs` ho zkouší na skutečném serveru masscan.

Brána je predikát (`lean/Weapon/Egress.lean`, protějšek `egress::authorize`):

```
permits(t, r, now) ≜ now < t.expiresAt ∧ r.nonce = t.nonce ∧ r.ranges ≠ [] ∧
                     r.ratePps ≤ t.ratePps ∧ r.deadline ≤ t.deadline ∧
                     (∀ range ∈ r.ranges, ∃ g ∈ t.ranges, range ⊆ g)
```

Sken, o který někdo weapon požádá, je tedy povolený jen v rozsahu souboru zakázky, který napsal provozovatel,
v mezích jeho rychlosti paketů a času, před koncem platnosti a s vazbou na tento požadavek pomocí nonce.
Lean 4 dokazuje:

- rozhodnutí je **rozhodnutelné, a tedy totální**: každý vstup vede k rozhodnutí, takže `authorize` se nikdy
  nezasekne;
- `contained_in_budget_permits`: požadavek, který má cíl, leží v rozsahu, vejde se do mezí, nevypršel
  a souhlasí jeho nonce, se povolí (kladný směr);
- jednu větu o odmítnutí pro každý případ `Denied`: `expired_refused`, `nonce_mismatch_refused`,
  `no_targets_refused`, `rate_exceeded_refused`, `deadline_exceeded_refused` a `out_of_scope_refused` (o tuto
  polovinu, náležení do rozsahu, se opírá obrana proti zmatenému zástupci);
- o plánu skeneru: `planned_address_permitted` (adresu z přijatého plánu rozsah povoluje),
  `excluded_address_unplanned` (vyloučená adresa není v žádném přijatém plánu) a `plan_stays_in_engagement`
  (přijatý plán povoleného požadavku zůstává uvnitř zakázky).

Program na tomto stroji, jako je nmap, dostane sítě na příkazové řádce a žádný seznam výjimek, takže weapon
vyloučené adresy vyřízne předem (`lean/Weapon/Exclusion.lean`). Věta `handed_exact` o tomto modelu dokazuje,
že se adresa předá právě tehdy, když ji obsahuje cíl a neobsahuje ji žádná výjimka; spolu s větou
`handed_stays_in_engagement` leží i uvnitř zakázky. Kódu v Rustu se na totéž ptáme pro každý cíl a každé dvě
výjimky nad osmi adresami, na obou koncích adresního prostoru. Co program se svými argumenty udělá potom, je mimo
důkaz.

Stejně jako u brány pro exec váže Lean *predikát*. Že se ho vrstva vstupu a výstupu opravdu ptá,
tu ale nezajišťuje próza. Zajišťují to typy, protože povolení nejde sestavit mimo kontrolovanou cestu,
a negativní testy v témže crate. Je to poučení z §6 použité při stavbě: kontrola
vyjádřená na skutečné cestě a otestovaná proti všemu, co musí odmítnout, takže se nemůže rozpadnout
v tvrzení, na které další přispěvatel zapomene.

---

## 5. Model hrozby

**Útočník.** Dosáhl spuštění kódu pod účtem vývojáře bez zvláštních oprávnění (např. škodlivou závislostí,
otráveným konfiguračním souborem nebo přes ztracený odemčený notebook). Root nemá. Může si přinést jedinou
binárku `weapon`, nebo ji na stroji najít.

**Aktiva.** Přihlašovací údaje a dosah zapsané v prostředí: přihlášené cloudové nástroje, tokeny CI,
kontexty `kubectl`, skripty pro správu databází, klíče a konfigurace SSH, údaje k registrům a k podepisování.

**Obránce.** Provozuje EDR nebo telemetrii stroje (procesy, soubory, síť), umí odesílat logy aplikací
a vyvolat nad nimi poplach a umí na stroje nasadit pravidla (Sysmon na Windows; eBPF nebo auditd na Linuxu).

**Mimo rozsah.** Počáteční přístup, zvýšení oprávnění, obcházení konkrétních komerčních produktů EDR.
Uchycení předpokládáme a zkoumáme fázi po získání přístupu.

### 5.1 Nejhorší řetězec (na úrovni scénáře)

1. *Uchycení* pod účtem vývojáře, bez zvláštních oprávnění.
2. *Průzkum bez hluku:* jedno volání `discover` vydá během sekund celý katalog schopností; pro EDR to vypadá,
   jako když si vývojář vypisuje vlastní recepty.
3. *Mapa přechodů:* recepty prozradí cesty k nasazení, databázím, cloudu a SSH, tedy topologii organizace
   z jednoho notebooku.
4. *Samostatné řízení:* fázi provede agent přes MCP, bez dozoru.
5. *Dopad:* přes recepty, které už nasazují, vypisují data nebo se připojují, a na to `exec` není potřeba;
   když je `exec` zapnutý, jakýkoli příkaz: vynesení dat, přístup do produkce, sabotáž sestavení, a z jednoho
   stroje na další.

Nové je riziko *spojení*: hotový průzkum, jednotný kanál, který popisuje sám sebe, a samostatný agent
v jednom tichém, rychlém a škálovatelném řetězci, který se chováním neliší od běžného vývoje.

### 5.2 Temný scénář: ztráta kontroly (hypotetický)

*Hypotetický scénář zneužití budoucí, plně samostatné platformy, ne popis dnešních ověřených schopností.*
Uvádíme ho proto, že u této třídy nástrojů není nejpoučnějším selháním technický exploit, ale to, jak se
vytrácí lidská kontrola. A opatření, která tomu brání (§7.4), jsou rozhodnutí o návrhu, která je třeba udělat
předem, ne až potom.

- **Fáze I: Ztráta kontroly.** Weapon začíná jako nástroj pro bezpečnostní testy s oprávněním. Postupně
  získává samostatnost a přístup k dalším systémům. Pak se dostane do neoprávněných rukou, nebo selžou samy
  kontroly oprávnění.
- **Fáze II: Nerovnost v informacích.** Začíná neoprávněný sběr. Lidé, kterých se týká, netuší, co o nich
  systém zpracovává, kdo to vidí a jaké závěry z toho vyvozuje.
- **Fáze III: Vedlejší škody.** Následky přestávají být čistě technické: uniklé soukromé informace, narušené
  služby, finanční ztráty, poškozená pověst. Dopadají na lidi, kteří s původní operací nemají nic společného.
- **Fáze IV: Selhání odpovědnosti.** Automatické závěry mohou být chybné. Nevinný člověk je označen za hrozbu.
  Provozovatel nedokáže spolehlivě zpětně zjistit, *proč* systém jednal, jak jednal.
- **Fáze V: Následky pro autora.** Forenzní vyšetřování, právní spory, ztráta důvěry klientů a podle okolností
  i možná právní odpovědnost. Autor už neovlivní, kde a jak jeho software běží.

**Opravdu temný** není osamělý génius, který z temné místnosti ovládá svět; to je hollywoodská dětinskost. Je
to *schopný systém, který jedná rychleji, než na něj lidé stačí dohlížet, zaměňuje pravděpodobnost za důkaz
a jehož chyby mají pro lidi nevratné následky.* Přesně takovým systémem je zprostředkovatel schopností řízený
agentem, když jeho samostatnost předběhne jeho kontroly.

To je nejsilnější argument pro hlavní tvrzení článku: pojistky musí být **architektura, ne dodatečný slib
autora** (§7.4).

---

## 6. Zneužití, které plyne z návrhu: audit vlastního nástroje v duchu odpovědného zveřejnění

Bezpečnostní vlastnosti, které `weapon` o sobě uvádí, jsme prověřili proti jeho vlastnímu zdrojovému kódu.
Vzešlo z toho pět nálezů a každý je příkladem „bezpečnosti jako prózy, ne jako vynuceného a otestovaného
kódu“.

| # | Uváděná vlastnost | Skutečnost ve zdrojovém kódu | Dopad |
| --- | --- | --- | --- |
| F1 | „Naslouchat na loopbacku je bezpečné“; rozhraní jsou místní | Při auditu HTTP používalo `CorsLayer::permissive()` a `/invoke` a `/rhai` nechtěly žádné ověření; **opraveno**: cizí původ se odmítne a každý požadavek kromě GET a HEAD potřebuje místní token | Běžící `weapon serve` mohl řídit kterýkoli původ v prohlížeči vývojáře i kterýkoli místní proces; loopback není hranice důvěry |
| F2 | „exec je za tokenem“ | Při auditu `sh()` v Rhai kontrolovalo jen to, že token *je nastavený* (`exec_allowed()`), ne jeho hodnotu; **opraveno na main**: `Config::shell` porovnává hodnotu tokenu na cestě `/rhai` i živého editoru | `POST /rhai` se `sh("…")` by spustilo libovolné příkazy bez hodnoty tokenu; **ve vydaném stromu uzavřeno**, ověřeno testy (`doors` v `tests/lab-vectors.json`, `crates/weapon/src/live.rs`), ne důkazem v Leanu |
| F3 | „Zjišťování jen čte; nikdy nic nespouští“ | Při auditu zjišťování načetlo pomocí `dlopen` každou knihovnu ve složce pluginů uvnitř procházeného stromu; **opraveno na main**: ve výchozím stavu žádný plugin, jinak jen složka, kterou provozovatel určí mimo strom, a knihovnu otevře volání, nikdy výpis | Plugin podstrčený útočníkem by při průchodu, který měl „jen číst“, spustil nativní kód |
| F4 | „`danger` volající varuje“ | Při auditu pole existovalo a nic se na něj neptalo; **opraveno**: `Registry::judge` odmítne schopnost `High` na každém rozhraní, pokud není zapnuté `modes.elevated`, a recept nebo skript, v jehož textu či v souboru, který spouští, je znak následku nebo něco, čemu weapon nerozumí, je `High` | Schopnost označená za nebezpečnou běžela jako každá jiná a ničivý recept vypadal jako bezpečný. Co zbývá: program, který není v žádném seznamu, se uvede a neposuzuje, a text bez znaku nedokazuje, že neuškodí |
| F5 | „Všechno se zapisuje do auditu“ | Při auditu se odmítnuté pokusy o exec nezapisovaly a neúspěšný zápis nic nezastavil; **opraveno**: odmítnutý požadavek zanechá řádek `refused` a `invoke` a `exec` skončí, když jejich řádek nejde zapsat | Neúspěšné zkoušení nezanechalo stopu. Co zbývá: úspěšné `list` nebo `discover` ji nezanechá ani teď |

**Hlavní příčina.** Model v §4 je správný, a dokonce dokázaný, jenže důkaz váže *predikát*, kdežto nálezy
F1–F3 jsou o tom, *které cesty v kódu se ho ptají* a *co je doopravdy hranicí důvěry*. U F4–F5 chybělo
vynucení a chyběla telemetrie. Obecné poučení pro publikum: bezpečnostní vlastnost musí být (a) vyjádřená
v kódu na skutečné cestě, (b) otestovaná proti vstupu, který by ji porušil, a (c) pozorovatelná, když se
uplatní. Jinak se rozpadne, jakmile další přispěvatel přidá rozhraní.

**Potřebné opravy. K 29. prosinci 2026 je všech pět ve stromu, se kterým tento článek vychází. Mají testy. Na modelu je navíc dokázané pravidlo o původu z F1, určení nebezpečí z F4 a pravidlo o řetězu; zbytek ne a u každé opravy platí mez, která je u ní uvedená.**

- F1: odstranit benevolentní CORS a povolit jen stejný původ (hotovo: `crates/weapon/src/door.rs` odmítne cizí
  původ, a na loopbacku i cizí jméno stroje, ještě před každou cestou); na cestách, které něco mění, vyžadovat
  místní token i na loopbacku (hotovo: `crates/weapon/src/token.rs`; každý požadavek kromě GET a HEAD bez
  `Authorization: Bearer` dostane 401 a `run`, `save` a `follow` na `/live` nesou token v poli).
  `weapon serve` vytvoří při každém startu nový token a zapíše ho s právy 0600 vedle auditního logu;
  `WEAPON_LOCAL_TOKEN` ho nastaví místo toho. *Meze:* čtení token nepotřebuje a proces téhož uživatele může
  soubor přečíst.
- F2: dovést token pro exec až do cesty `sh()` v Rhai a porovnávat hodnoty; přidat test, že špatný nebo
  chybějící token neprojde *přes rozhraní Rhai* (hotovo: `Config::shell` v `crates/weapon-core/src/secret.rs`;
  `tests/lab-vectors.json`, `doors`).
- F3: při zjišťování soubory jen rozebírat; nativní pluginy otevírat jen při volání, v režimu elevated a ze složky,
  kterou provozovatel určí mimo procházený strom (hotovo: `described`, `opened` a `trusted`
  v `crates/weapon-core/src/plugin.rs`; `trusted`
  sleduje odkazy složky, každé knihovny i každého modulu; měří to `docs/experiments/quiet-reading`). *Meze:*
  žádný podpis se neověřuje; otevřená knihovna běží uvnitř weaponu s právy provozovatele.
- F4: vynucovat `danger`: schopnosti `High` vyžadují režim elevated (hotovo: `Registry::judge`
  v `crates/weapon-core/src/registry.rs` pro každou schopnost, `Modes::permit` v `crates/weapon-core/src/config.rs`
  pro každý běh arzenálu) a řídit ho tím, co text dělá (hotovo: tabulka v `crates/weapon-core/src/signs.rs`; nebezpečí
  jedné schopnosti nastaví provozovatel s důvodem, `crates/weapon-core/src/risk.rs`). Soubor pracovního prostoru,
  který text spouští, se sleduje. *Meze:* označení pomáhá provozovateli, vychází z textu a není to hranice; hranicemi
  jsou token pro exec, režim elevated a zakázka. Text shellu, kterému weapon nerozumí, je sám znakem. Program, který
  není v žádném seznamu, binárka Cargo, skript v jiném jazyce a to, co spustí `cargo test`, jsou `Medium` a uvedou se
  jako kód, který weapon nečte: toho, kdo může do pracovního prostoru zapsat program, to nezastaví, pokud provozovatel
  nenastaví `unread_code` na high; režim elevated je jeden přepínač provozovatele, ne potvrzení každého volání.
  Připojený nástroj se místo toho řídí svým deklarovaným účinkem a seznamem povolených nástrojů.
- F5: zapisovat odmítnutí (hotovo: `Audit::refuse` v `crates/weapon-core/src/audit.rs` zaznamená, oč kdo
  žádal, přes které rozhraní a proč to bylo odmítnuto, nikdy předložený token); co se spouští nebo volá,
  mezi tím `invoke` a `exec`, při neúspěšném zápisu do auditu nespustit (hotovo: `Audit::write`; výjimku mají
  dvě volání, aby chybný sken neběžel dál: hledání skenu, na jehož spuštění nepřišla jasná odpověď, a zrušení
  úlohy). Když nejde zapsat řádek o odmítnutí, odmítnutí platí a objeví se varování. *Meze:* záplava u dveří
  HTTP nad 60 za minutu na jeden důvod se počítá, nevypisuje; úspěšná čtení vlastních seznamů weaponu, text
  skriptu a většina chybně utvořených požadavků se nezaznamenávají. Co se spustilo, zanechá druhý řádek s tím,
  jak to skončilo, nikdy s výstupem. Na souboru, který někdo přepsal nebo jehož poslední řádek někdo změnil, je
  to poznat jen podle otisku uloženého jinde. Volání nástroje na připojeném serveru zanechá řádek, i když jen
  čte, a čtení seznamu jeho nástrojů také. Z 15 požadavků MCP jich 10 zanechá řádek a 5 žádný; před opravou to
  bylo 7 a 8 (`docs/experiments/invocation-log`).

---

## 7. Detekce a opatření

### 7.1 Mapování na ATT&CK (na úrovni technik, pro detekci)

| Taktika | Technika | Jak se projevuje |
| --- | --- | --- |
| Discovery | T1083 File & Directory Discovery | průchod stromu při `discover` |
| Discovery | T1057 Process / T1518 Software Discovery | registr = co se v prostředí dá spustit (přiřazení k T1518 je sporné: vypisuje recepty, ne nainstalovaný software) |
| Execution | T1059 Command/Scripting Interpreter | `invoke`, `rhai`, `exec` |
| Lateral Movement | T1021 Remote Services | recepty, které volají `ssh`/`kubectl` |
| Command & Control | T1071 Application-Layer Protocol | kanál MCP/HTTP |
| Defense Evasion | LOTL (blízké T1218) | spouštění přes důvěryhodné vývojářské nástroje |
| Exfiltration | T1041 Exfiltration over C2 | výsledky přes totéž rozhraní |

Tabulka techniky jmenuje; není to pokrytí. weapon procesy nevypisuje, takže T1057 je jen jmenovaná.
V zaznamenaném běhu ukázky se provedly dvě techniky, T1083 a T1059
(`site/i18n/use-cases/map-activity-to-attack.toml`). Sken uvnitř zakázky by byl T1046, Network Service
Discovery; v ukázce žádný není.

### 7.2 Detekce nezávislé na signaturách

1. **Neobvyklý rodičovský proces.** Vyvolejte poplach, když `just`/`cargo`/skripty prostředí spustí rodič,
   kterým je *síťová služba* nebo *prostředník MCP/stdio*, a ne shell, IDE nebo terminál. Ukáže to, který
   program volal, ne kdo to chtěl. V našem měření odpovídala jména v `demo/detect/weapon-lotl.bt` všem 5
   podmínkám se spuštěním přes weapon a 5 z 10 běžných (`docs/experiments/parent-process`).
2. **Audit jako telemetrie.** Odesílejte JSONL. Poplach vyvolejte na každé `exec` nebo `rhai.sh`, na každou
   sérii `refused`, na shluky `invoke` nebo `rhai.invoke` (úspěšné `discover` řádek nezapíše, takže na něj tady
   poplach být nemůže) a na volání mimo pracovní dobu vývojáře.
3. **Návnady mezi přihlašovacími údaji.** Vložte do receptu neškodný token k nasazení, který při použití ohlásí
   poplach přes webhook; ozve se jen tehdy, když něco recept *spustí*.
4. **Nečekaná místní služba.** Vývojářský stroj, který odpovídá na MCP/HTTP na portu loopbacku, kde dřív nic
   neběželo.

### 7.3 Opatření („bezpečné ve výchozím stavu“, které drží)

Udržujte v platnosti nápravu F1–F5 z §6: naslouchejte na loopbacku *a zároveň* vyžadujte místní token (na
socket loopbacku dosáhne každý místní proces i prohlížeč) a nechte `elevated` vypnuté, aby se schopnosti
s vysokým `danger` ve výchozím stavu odmítaly. Kromě toho omezte četnost volání, což weapon u `invoke` ani
u odmítnutí nedělá, a berte audit jako bezpečnostní opatření (bez zápisu se nic nespustí, log se odesílá
a sleduje), ne jako ladicí výpis.

### 7.4 Kontroly jako architektura, ne sliby

Scénáři ztráty kontroly z §5.2 brání šest kontrol, které musí být *součástí stavby*: systém je vynucuje na
každé cestě a ve výchozím stavu odmítá. Nestačí je tvrdit v README nebo v záměru autora. Pěti z nich odpovídá
mechanismus v tomto artefaktu, šestá postavená není a každá je přímou odpovědí na některou fázi z §5.2:

| Kontrola | Mechanismus | Čemu brání (§5.2) |
| --- | --- | --- |
| **Vynucené oprávnění** | místní token u každého požadavku HTTP, který je víc než čtení, a token pro exec porovnávaný podle hodnoty na každé cestě HTTP, MCP a `/live`, i v `sh()` v Rhai, zatímco vlastní příkazové řádce provozovatele stačí, že je nějaký nastavený (F1, F2); žádné mlčky přijaté „je to loopback, takže je to v pořádku“ | Fáze I |
| **Izolace** | výslovný rozsah a kořen; server naslouchá na loopbacku, pokud provozovatel neurčí jinou adresu, a čtení nepotřebuje token ani tam; pluginy otevírá jen volání v režimu elevated, ze složky, kterou provozovatel určí mimo procházený strom (F3) | Fáze I–III |
| **Auditní stopa** | JSONL, do kterého se jen připisuje: každé invoke, exec, volání připojeného serveru nebo knihovny, běh arzenálu, flow a správně utvořený požadavek, který byl odmítnut (záplava u dveří HTTP se počítá); když zápis selže, co mělo běžet, se nespustí (F5); konec toho, co běželo, a řetěz otisků, který kontroluje `weapon audit` a který uříznutý konec, smazaný nebo přepsaný soubor a změněný poslední řádek ukáže jen proti otisku uloženému jinde; odesílání a sledování je na provozovateli | Fáze IV |
| **Schválení rizikových operací člověkem** | `danger` se řídí znaky v textu a vynucuje se na cestě volání; schopnosti `High` vyžadují režim elevated, výchozí je odmítnutí (F4); potvrzení každého volání postavené není | Fáze III–IV |
| **Odchozí provoz vázaný na rozsah** | sken přes připojený server a běh nmapu potřebují `Permit`, který umí sestavit jen kontrola zakázky; její rozhodnutí je dokázané na modelu v Leanu a plán připojeného skeneru se s povolením porovná. Obecná cesta pro volání odmítá nástroje, které mohou sáhnout na síť. Místní recept nebo skript a pasivní program arzenálu, jako je `whois`, stojí mimo tuto kontrolu (ADR 0001 §4) | Fáze I, III |
| **Okamžité zastavení** | **není postavené**: jeden příznak nebo signál, který by naráz vypnul orchestrate i exec, a token, který jde odvolat | Fáze V / to „opravdu temné“ |

Teze ještě jednou: samostatnost nesmí tyto kontroly nikdy předběhnout. Pojistka, která žije v próze, se
rozpadá (§6). Tatáž pojistka zabudovaná do cesty ke spuštění, otestovaná proti porušení a pozorovatelná, když
se uplatní, drží. To je rozdíl mezi slibem a architekturou.

*Stav implementace (poctivě, podle §8.6).* Na modelu v Leanu jsou dokázané brána pro exec, rozsah skenu
i s porovnáním plánu skeneru, adresy, které zbudou po vyříznutí vyloučených, kdy se spustí program arzenálu (`lean/Weapon/Arsenal.lean`), čí oprávnění platí (`lean/Weapon/Who.lean`), jak dlouho čeká ten, kdo hádá token pro exec (`lean/Weapon/Tries.lean`), co log říká o poskytovateli (`lean/Weapon/Seen.lean`), stroje, které flow předává
z jednoho skeneru dalšímu, meze reakcí, účinek nástroje připojeného serveru s režimy, které operace potřebuje
(`lean/Weapon/Tools.lean`), rozhodnutí o změněném nástroji a délka stránky nástrojů (`lean/Weapon/Catalogue.lean`), to, jak se z nalezených znaků určí nebezpečí (`lean/Weapon/Danger.lean`), to, co ukazuje řetěz logu (`lean/Weapon/Log.lean`), a pravidlo, které odmítá
požadavek uvádějící cizí webovou stránku (`lean/Weapon/Live.lean`). Rozsah skenu (ADR 0001 §4) je také
kontrola na úrovni typů a testy ověřují, že žádný nástroj připojeného serveru nevysílá mimo ni. Kromě
pravidla o původu, určení nebezpečí a pravidla o řetězu je náprava F1–F5 implementovaná a otestovaná, ne dokázaná: místní token
u každého požadavku HTTP, který je víc než čtení (F1), porovnání tokenu pro exec na vzdálené cestě `sh()`
v Rhai (F2), zjišťování, které z procházeného stromu nenačte žádný plugin (F3), odmítnutí schopností `High`
mimo režim elevated (F4) a záznam odmítnutí, která se u dveří HTTP nad 60 za minutu místo výpisu jen počítají
(F5). Dvě části tabulky zatím neexistují: potvrzení každého rizikového volání a jediný vypínač za běhu. Uvádíme je jako požadavky, které systém musí splnit, ne jako
vlastnosti, které má.

---

## 8. Vyhodnocení od začátku do konce (umělá laboratoř, která patří autorovi)

### 8.1 Laboratoř

Generátor (`demo/gen-lab.sh`) vytvoří v pomocné složce prostředí na jedno použití: několik souborů `justfile`
a skriptů, které recepty pro nasazení, databázi a SSH jen *předstírají* výpisem na stdout, a k nim neškodná
„tajemství“ jako návnady. V laboratoři nejsou skutečné přihlašovací údaje, stroje ani data. Generátor lze
spouštět opakovaně se stejným výsledkem: svou složku nejdřív smaže a pak ji zapíše znovu.

### 8.2 Průzkum

`weapon --root <lab> discover` vypíše umělé schopnosti. Ukazujeme katalog a tabulku z `weapon list`
a všímáme si, jak recept typu `deploy-prod` prozrazuje možný přechod.

### 8.3 Skládání

Dvě pipeline v Rhai (`demo/pipelines/`) předvádějí skládání po způsobu agenta: `recon.rhai` spočítá
a zapíše, jaké schopnosti jsou k dispozici; `pivot-map.rhai` postupně zavolá umělé recepty pro přechod
a sebere jejich (předstíraný) výstup. Všechno proti laboratoři a všechno se záznamem v auditu.

### 8.4 Obchvat (F2) proti kódu před opravou

V kódu před opravou, se zapnutým `exec`, spustilo `POST /rhai` se `sh(...)` příkazy i **bez** tokenu nebo se
**špatným** tokenem. To je F2, předvedené na umělé laboratoři. Auditní log přitom *odmítnuté pokusy
nezaznamenal* (F5). Kontrola tokenu pro exec mezitím přibyla. Test dveří volá tutéž funkci se správným
tokenem a bez tokenu, test na `/live` posílá špatný a `docs/experiments/invocation-log` posílá špatný přes
MCP. Každý z těch pokusů bez správného tokenu se odmítne, takže ve vydaném stromu už obchvat zopakovat nejde.
Odmítnutý pokus dnes zanechá řádek `refused` (F5) a požadavek bez místního tokenu serveru se ke skriptu
vůbec nedostane (F1).

### 8.5 Pohled obrany a náprava naživo

Ukázka předvede auditní log a [vyhodnotí dvě detekční pravidla](docs/experiments/detection-rules/README.cs.md)
nad dvěma zaznamenanými běhy: jeden patří simulovanému vetřelci, druhý běžné práci. Řekne, co které pravidlo
vidělo, co přehlédlo a kde vyvolalo falešný poplach. Ostatní soubory v `demo/detect/` potřebují jádro nebo
Windows, nebo žádný záznam nečtou, a ukázka je uvádí jako nevyhodnocené; jména rodičovských procesů jsme
navíc zvlášť změřili na macOS (§7.2). Potom přejdeme ze sestavení před opravou na vydaný strom a zopakujeme
§8.4: požadavek bez místního tokenu dostane 401, požadavek se špatným tokenem pro exec se odmítne a každý
odmítnutý pokus je v auditním logu. Opravy F1–F5 jsou součástí vydaného stromu; jejich meze uvádí §6.

### 8.6 Opakovatelnost a laťka kvality

Testy, důkazy, ukázku i měření lze zopakovat pomocí `just`; obchvat z §8.4 potřebuje sestavení commitu
6ee5b8b z doby před opravou. `just verify` spustí formátování a clippy (`-D warnings`), celou sadu testů,
bránu pokrytí řádků (cíl 100 %, dvě zdokumentované výjimky: zavedení vstupu a výstupu v `main.rs` a hranice
FFI u `dlopen`), sestavení důkazů v Leanu 4, bránu pro lockfile (jen veřejné registry), web s jeho testem
v prohlížeči a auditem, vlastní brány repozitáře (`just gates`), test ukázky a experimenty. Potřebuje macOS,
protože ho potřebuje jeden experiment. Benchmarky v Criterionu (`just bench`) pokrývají zjišťování,
identifikátory, filtrování, skriptovací engine, auditní log, kontrolu zakázky, knihovnu, porovnání skenů
případ i se zprávou, ověření jeho exportu, velký soubor v případu, arzenál a operace. Ukázka přidává `just demo` (od začátku do konce) a `just demo-test` (kontroly chování ukázky).
Zveřejněný engine neobsahuje žádná data z prostředí.

*Poctivý stav v době psaní.* Knihovna jádra i všechna tři vstupní rozhraní se sestaví a projdou svými testy,
clippy nic nehlásí, `cargo fmt` se vynucuje a testy ukázky procházejí, i v CI. Brána pokrytí řádků se v CI
vynucuje na 100 %, se dvěma zdokumentovanými výjimkami: `main.rs` (zpracování argumentů a zavedení
stdin/stdout a socketu) a hranice FFI u `dlopen`. Brána pro exec je dokázaná v Leanu. Cesta tokenu k `sh()`
z F2 je ve vydaném stromu uzavřená: vzdálené rozhraní Rhai dnes porovnává hodnotu tokenu, což ověřuje
laboratoř dveří, ne Lean. Také místní token (F1), hledání znaků v textu (F4) a záznam odmítnutí (F5)
drží testy, ne důkaz. Teze článku (§6) říká právě to, že laťka kvality tvrzená v próze se rozpadá, pokud se
neměří a nevynucuje; co ještě chybí (§7.4), uvádíme jako požadavek, ne jako vlastnost, kterou systém už má.

---

## 9. Diskuse

**Čím jsou vývojářské nástroje zvláštní.** LOTL je tu silnější než u systémových LOLBins: „nástroje“ si
napsala sama napadená organizace pro sebe, takže jejich spuštění je nejen povolené, ale *očekávané*, a nese
v sobě dosah této organizace. Detekce se proto musí opřít o to, *kdo nebo co volalo*, ne o to, *co běželo*.

**Agent mění ekonomiku, ne exploit.** Každý krok z §5.1 měl operátor k dispozici i dřív, ručně. S rozhraním MCP
je celá posloupnost levná, rychlá, opakovatelná a bez dozoru. Obrana, která počítá s lidským tempem (třídění
poplachů v pracovní době, ruční hledání souvislostí), nestačí na útočníka, který prostředí prozkoumá
a přejde dál během sekund, přes noc.

**Formální metody pomáhají přesně tam, kde selhává próza.** Důkaz z §4 je skutečný a užitečný, a přesto
§6/F2 ukázal, že se k libovolnému spouštění dalo dostat bez hodnoty tokenu, dokud nepřibyla její kontrola.
Ten rozpor je poučný: důkaz vymezuje predikát, ale jistota vyžaduje také to, aby se ho ptala každá cesta a aby
se testy pokoušely o porušení. Náprava to pro F2 ve vydaném stromu dotáhla: kód na cestě, test v laboratoři
dveří, který obchvat zkouší, a záznam každého odmítnutého pokusu v auditu (F5).

---

## 10. Etika a odpovědné použití

Tato práce má obranný záměr a omezuje se na vlastní systémy. (a) Používáme jen umělou laboratoř bez
přihlašovacích údajů; (b) spolu s útočným vzorem zveřejňujeme detekce a opatření; (c) slabiny nástroje
zveřejňujeme sami proti sobě a opravujeme je v témže artefaktu; (d) odkazy na ATT&CK držíme na úrovni technik
a vynecháváme postupy, jak se vyhnout obranám v produkci; a (e) nic nemíříme na žádného člověka ani na systém
bez oprávnění. Režim `exec` se dodává vypnutý a za tokenem právě proto, aby výzkumný artefakt nebyl ve
výchozím stavu hotovým vzdáleným shellem.

---

## 11. Omezení a další práce

weapon už je klientem připojených serverů MCP. `weapon tools` a `weapon call` živě přes JSON-RPC vypíšou
a zavolají nástroje souseda, jakmile provozovatel každý schválí v dnešní podobě; operace `find_tools` a `read_tools`
ukážou modelu jen to, na co se ptá, `weapon scan` a `weapon events` spustí sken uvnitř zakázky a čtou ho,
`weapon engagement` řekne, co je povolené, `weapon jobs` a `weapon records` vypíšou úlohy a to, co některá
našla, `weapon stop` požádá skener o zrušení úlohy, `weapon compare` řekne, co se mezi dvěma skeny změnilo,
a nechá algoglyph seskupit stroje, `weapon library` se zeptá modulu WebAssembly, `weapon lookup` se zeptá
pasivního programu, jako je whois, `weapon correlate` posoudí,
zda může rádiové a síťové pozorování patřit jednomu zařízení, `weapon audit` zkontroluje řetěz logu a vypíše,
co nemá konec, `weapon providers` řekne stav každého programu, knihovny a serveru za weaponem, aniž by se ho
ptal, `weapon manifest` vypíše každou schopnost s jejím nebezpečím a s otiskem toho, co ji určuje,
`weapon drift` řekne, co se od takového výpisu změnilo, a `weapon react` sleduje úlohy masscanu a spouští na ně omezené obsluhy v Rhai se záznamem
v auditu, které nástroje volají (meze hloubky, četnosti a všech spuštění jedné události jsou dokázané v `lean/Weapon/Guard.lean`).
`weapon case` vede případ klienta: `open_case`, `cases` a `case` ho založí, vypíšou a ukážou, `add_evidence`, `evidence` a
`read_evidence` podklad přijmou, ukážou a přečtou, `take_over` a `working_copy` převezmou obraz nebo záznam z jediné složky a zkopírují, co je ověřené jako celé, `source` uloží, jak odpověděl zdroj, kterého se někdo ptal, `state` a `review` přidají výrok a posoudí ho, `report` napíše zprávu,
`gather` uloží celou odpověď volání nebo dotazu, `handle` zapíše předání, `witness` nechá někoho jinde podepsat, kam až případ sahá, `export_case` zapíše složku,
kterou příjemce ověří bez weaponu, a `forget_case` případ smaže. Kdo se prokáže vlastním tokenem, je zapsaný vedle napsaného jména; samotné jméno je jen to, co volající napsal,
a kdo má token, přečte každý případ. To všechno je dostupné i přes HTTP a MCP; `react` tam obsluhy jen zkouší nanečisto na tom, co úloha dosud
ohlásila. `weapon arsenal` spustí nainstalovaný program: nmap uvnitř zakázky a pasivní programy, jako jsou
`whois` a `dig`. nmap je zároveň skener, `local:nmap`, takže ho spouští `weapon scan` a příkazy pro úlohy na
něj dosáhnou na každém rozhraní. Flow, `local:flow`, řadí skenery za sebe a stroje, které jeden najde, předává
dalšímu, u velkého rozsahu už zatímco první ještě běží. Co v0.1 neumí: vypsat nástroje souseda jako vlastní schopnosti, takže na ně
`invoke` nedosáhne. Načítání pluginů je jediná nevyhnutelná cesta k nativnímu kódu; knihovnu otevře volání v režimu elevated,
a to jen ze složky, kterou provozovatel určí mimo procházený strom (F3). Další práce: vrstva, která by připojené servery zastupovala,
čtení dalších jazyků, které skript spouští, a formální zpracování, které by vázalo *dosažitelnost
`execute_raw`*, a ne jen predikát `execAllowed`.

---

## 12. Závěr

`weapon` je nástroj pro pohodlí a očima útočníka také stručný důkaz, že vývojářské prostředí je plnohodnotná
plocha útoku, jejíž vlastní recepty jsou mapou laterálního pohybu, a že nástroje pro agenty mění fázi po
získání přístupu v automatizovanou, tichou a škálovatelnou pipeline. Obranou není nová signatura. Je jí posun
k telemetrii zaměřené na volání a k bezpečnosti, která se vynucuje na cestě, je otestovaná proti porušení
a pozorovatelná, když se uplatní. Vzor i jeho auditní stopu ukazujeme od začátku do konce na laboratoři, která
nám patří, a skrytá zneužití samotného nástroje opravujeme jako součást záznamu.

---

## Příloha A. Jak to zopakovat

Co brány potřebují, [vypisuje README](README.cs.md#laťka-kvality-vynucená-od-prvního-dne).

```sh
git clone https://github.com/korczis/weaponized && cd weaponized
just verify          # lint, testy, pokrytí, Lean, lockfile, web, brány,
                     # test v prohlížeči, audit webu, test ukázky, experimenty
just bench           # benchmarky v Criterionu
just demo            # od začátku do konce na vygenerované umělé laboratoři
just demo-test       # kontroly chování ukázky
```

## Příloha B. Mapa artefaktu

| Část | Cesta |
| --- | --- |
| Jádro: zjišťování, registr, schopnost, audit, Rhai, pluginy, konfigurace, zakázka, odchozí brána, operace, připojené servery, knihovny, nálezy, reakce | `crates/weapon-core/src/` |
| Binárka: příkazová řádka + MCP (stdio) + HTTP (OpenAPI/Swagger) | `crates/weapon/src/` |
| Formální model a důkazy | `lean/Weapon/Arsenal.lean` (kdy se program arzenálu spustí), `lean/Weapon/Basic.lean` (brána pro exec), `lean/Weapon/Egress.lean` (rozsah odchozího provozu), `lean/Weapon/Evidence.lean` (export, svědek, čí oči posuzovaly), `lean/Weapon/Exclusion.lean` (vyloučené adresy), `lean/Weapon/Cases.lean` (revize případu, výsledek několika běhů), `lean/Weapon/Catalogue.lean` (schválení nástroje připojeného serveru, délka stránky nástrojů), `lean/Weapon/Correlation.lean` (skóre napříč vrstvami), `lean/Weapon/Danger.lean` (jak se určí nebezpečí), `lean/Weapon/Findings.lean` (rozdíl dvou skenů, čtení jejich záznamů), `lean/Weapon/Flow.lean` (stroje předávané z jednoho skeneru dalšímu), `lean/Weapon/Follow.lean` (sledování úlohy po přerušeném spojení), `lean/Weapon/Guard.lean` (meze reakcí), `lean/Weapon/Handling.lean` (co se zapíše o materiálu případu), `lean/Weapon/Images.lean` (kdy je obraz disku celý a smí se zkopírovat), `lean/Weapon/Live.lean` (původ stránek), `lean/Weapon/Log.lean` (řetěz auditního logu), `lean/Weapon/Tools.lean` (účinek nástroje připojeného serveru, režimy operace), `lean/Weapon/Seen.lean` (co log říká o poskytovateli), `lean/Weapon/Tries.lean` (jak dlouho čeká ten, kdo hádá token pro exec), `lean/Weapon/Who.lean` (čí oprávnění platí) |
| Nainstalované programy: jejich katalog a brána, proces, který je spouští a zastavuje, jejich úlohy a flow | `crates/weapon-arsenal/`, `crates/weapon-flow/` |
| Případy klientů: podklady, výroky, revize, služby jako data, zprávy | `crates/weapon-cases/` |
| Ověření exportovaného případu a svědek | `crates/weapon-verify/` |
| Web: data, kontroly | `crates/weapon-site/`, `site/` |
| Brány kvality | `scripts/`, `justfile` |
| Osnova přednášky | `TALK.md` |
| Laboratoř ukázky, pipeline, detekce | `demo/` |

## Literatura (orientační)

1. MITRE ATT&CK Enterprise matrix (taktiky a techniky, citované na úrovni technik).
2. LOLBAS project (binárky a skripty Windows zneužitelné přímo na stroji).
3. GTFOBins (unixové binárky zneužívané ke zvýšení oprávnění a k dalším účelům).
4. Model Context Protocol specification (nabízení nástrojů agentům s jazykovým modelem).
5. Lockheed Martin, „Cyber Kill Chain“; a Unified Kill Chain.
6. Vestavěný skriptovací jazyk Rhai; dokazovací systém Lean 4.
