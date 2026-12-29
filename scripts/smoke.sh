#!/usr/bin/env bash
# Starts every container with test packets in place of the exchange lines, then breaks things on purpose.
# Needs Docker, python3 and the image app:local. Leaves nothing behind. Takes about a minute.
set -euo pipefail
cd "$(dirname "$0")/.."

work=$(mktemp -d)
mkdir -p "$work/https" "$work/shares/backoffice" "$work/shares/oms-1" "$work/shares/day-files/2026-12-24" "$work/settings/mcx"
for name in db_owner db_app db_backup sign_in; do
    printf 'Smoke-%s' "$(od -An -N8 -tx1 /dev/urandom | tr -d ' ')" > "$work/${name}_password"
done
touch "$work/nse_member" "$work/mcx_member"
mkdir -m 1777 "$work/backups"
echo '<templates><template name="Test" id="1"><uInt32 name="Number"/></template></templates>' \
    > "$work/settings/mcx/MDIFastTemplates-1.1.xml"
cat > "$work/settings/opening-file.txt" <<E
file = opening_%d%m%Y.csv
fields = 9
segments = NSEFO
client = 1
symbol = 2
expiry = 3 as %d-%b-%Y
strike = 4
option type = 5
bought = 6
bought value = 7
sold = 8
sold value = 9
E
cat > "$work/settings/oms-sources.txt" <<E
[Dealers]
segment = NSEFO
file = oms-1/trades_%Y%m%d.txt
fields = 5
trade id = 1
side = 2
buy = B
sell = S
quantity = 3
price = 4
token = 5
E
chmod 755 "$work"
cat > "$work/env" <<E
APP_SECRETS_DIR=$work
APP_SHARES_DIR=$work/shares
APP_SETTINGS_DIR=$work/settings
APP_HTTPS_DIR=$work/https
APP_BACKUP_DIR=$work/backups
APP_FOLDERS=backoffice=local
APP_WEB_PORT=18080
APP_FEED_NSECM=233.252.0.1:41001@127.0.0.1
APP_FEED_NSEFO=233.252.0.2:41002@127.0.0.1
APP_FEED_BSECM=233.252.0.3:41003@127.0.0.1
APP_FEED_BSEFO=233.252.0.4:41004@127.0.0.1
APP_FEED_MCX=233.252.0.5:41005@127.0.0.1
APP_FEED_NSECD=233.252.0.6:41006@127.0.0.1
E

# Systemd shares the root mount with containers. A machine without it cannot pass later mounts on.
grep -q ' / / .* shared:' /proc/self/mountinfo || echo "APP_SHARES_PROPAGATION=rprivate" >> "$work/env"

compose() { docker compose -p smoke --env-file "$work/env" -f infra/compose.yaml "$@"; }

finish() {
    code=$?
    if [ "$code" -ne 0 ]; then
        echo "--- FAILED, last lines of every container"
        compose logs --tail 15 || true
    fi
    kill "${sender:-}" 2>/dev/null || true
    compose --profile restore down -v --timeout 20 >/dev/null 2>&1 || true
    # the copies belong to the user of the database
    docker run --rm -v "$work/backups:/backups" --entrypoint find postgres:18.7-trixie /backups -mindepth 1 -delete || true
    rm -r -- "$work"
    exit "$code"
}
trap finish EXIT

step() { printf '%3ds  %s\n' "$SECONDS" "$1"; }

# Ask from inside one container how a program is, until a line matches, or give up. Only the named program's own lines
# count: another one may still show what was true a moment ago.
expect() {
    local from=$1 about=$2 pattern=$3 text=""
    for _ in $(seq 60); do
        text=$(compose exec -T "$from" app status "$about" 2>&1 || true)
        if grep -Eq "$pattern" <<<"$text"; then return 0; fi
        sleep 0.5
    done
    printf 'no line of %s matches: %s\n%s\n' "$about" "$pattern" "$text"
    return 1
}

# The status command itself fails while something in core has failed.
packets() { { compose exec -T web app status core || true; } | sed -n 's/.*NSE cash prices .*receiving, \([0-9]*\) packets.*/\1/p'; }

# The command must fail and say why.
refuses() {
    local reason=$1 text
    shift
    if text=$("$@" 2>&1); then echo "should have failed: $*"; return 1; fi
    grep -q "$reason" <<<"$text" || { printf 'failed without saying "%s":\n%s\n' "$reason" "$text"; return 1; }
}

python3 - <<'E' &
import socket, time
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.setsockopt(socket.IPPROTO_IP, socket.IP_MULTICAST_IF, socket.inet_aton("127.0.0.1"))
while True:
    for n in range(1, 7):
        s.sendto(b"test packet", (f"233.252.0.{n}", 41000 + n))
    time.sleep(0.05)
E
sender=$!

step "all containers start and are healthy"
if ! text=$(compose up -d --wait --wait-timeout 90 --no-build --quiet-pull 2>&1); then echo "$text"; exit 1; fi

step "core receives all six segments"
for segment in "NSE cash" "NSE F&O" "NSE currency" "BSE cash" "BSE F&O" "MCX"; do expect core core "$segment prices +receiving"; done

step "every program reaches the others"
for role in core intake web; do
    expect web "$role" "ok +Database +connected, schema version [0-9]"
    for other in core intake web; do
        [ "$role" = "$other" ] || expect "$other" "$role" "ok +Program $other +answers"
    done
done

step "nobody sees anything before signing in, and then the pages show every program"
refuses "at least 8 characters" compose exec -T web app add-admin smoke <<<"short"
compose exec -T web app add-admin smoke <"$work/sign_in_password" | grep -q "smoke can sign in"
credentials=$(printf '{"username": "smoke", "password": "%s"}' "$(cat "$work/sign_in_password")")
ask() { curl -sS -b "$work/cookies" -c "$work/cookies" -H "Origin: http://127.0.0.1:18080" "$@"; }
ask http://127.0.0.1:18080/api/health | grep -q '"code":"not_signed_in"'
ask --json "$credentials" http://127.0.0.1:18080/api/session | grep -q '"username":"smoke"'
ask http://127.0.0.1:18080/api/health | grep -q '"name":"NSE F&O prices"'
ask http://127.0.0.1:18080/users | grep -q "<title>$(cat brand/name.txt)</title>"
refuses "without a certificate" compose run --rm --no-deps -e APP_WEB_ADDRESS=192.0.2.10 web

step "a trading day is loaded and reaches core"
cat > "$work/shares/day-files/2026-12-24/NSE_FO_contract_23122026.csv" <<E
FinInstrmId,UndrlygFinInstrmId,FinInstrmNm,TckrSymb,XpryDt,StrkPric,OptnTp,MinLot,BidIntrvl
100,1,FUTIDX,NIFTY,1483021800,-1,XX,65,5
E
refuses "NSE F&O .*ready with gaps: the closing prices of 23 Dec 2026 are missing" \
    compose exec -T intake app load-day 2026-12-24
expect web core "NSE F&O day .*24 Dec 2026, 1 contracts"

refuses "core: the loaded day has no contract of NIFTY" compose exec -T web app show-prices NIFTY 2026-12-24
text=$(compose exec -T web app show-prices NIFTY 2026-12-29)
grep -Eq "NSE F&O +future" <<<"$text" || { echo "no future in: $text"; exit 1; }

step "a margin file reaches core, and a margin follows from it"
losses=$(for n in $(seq 16); do printf '<a>%s</a>' $((n == 13 ? 1000 : -1000)); done)
cat > "$work/shares/day-files/2026-12-24/nsccl.20261224.i01.spn" <<E
<spanFile><date>20261224</date><futPf><pfId>1</pfId><pfCode>NIFTY</pfCode><fut><cId>1</cId><pe>20261229</pe>
<p>25000</p><cvf>1</cvf><ra>$losses<d>1</d></ra></fut></futPf>
<ccDef><cc>NIFTY</cc><pfLink><pfCode>NIFTY</pfCode><pfType>FUT</pfType></pfLink></ccDef></spanFile>
E
refuses "NSE F&O SPAN .*loaded 1 of 1 lines" compose exec -T intake app load-day 2026-12-24
expect web core "NSE F&O margin files .*nsccl.20261224.i01.spn"
printf 'segment,symbol,expiry,quantity\nNSEFO,NIFTY,2026-12-29,65\n' | compose exec -T intake app margin |
    grep -Eq "Total margin +97500.00"

step "opening positions reach core, and a line without a contract is listed"
cat > "$work/shares/day-files/2026-12-24/opening_24122026.csv" <<E
C1,NIFTY,29-Dec-2026,,XX,130,3250000,65,1650000
C1,OTHER,29-Dec-2026,,XX,65,6500,0,0
E
refuses "Opening positions .*loaded 1 of 2 lines" compose exec -T intake app load-day 2026-12-24
expect web core "ok +Positions +24 Dec 2026: positions 1, clients 1, trades 0"
expect web core "warning +Incomplete clients +C1"
text=$(compose exec -T intake app left-out)
grep -Eq "2 +C1 +.*OTHER" <<<"$text" || { echo "no line left out in: $text"; exit 1; }

step "a trade in the file of an order system reaches the positions"
printf 'C1,S,30,25100,100\nC2,B,65,25100,100\nC2,B,65,25100,999\n' > "$work/shares/oms-1/trades_20261224.txt"
expect web intake "warning +OMS Dealers +oms-1/trades_20261224.txt: 2 trades; .*1 lines wait for their contract"
expect web core "ok +Positions +24 Dec 2026: positions 2, clients 2, trades 2"
text=$(compose exec -T web app positions C1)
grep -Eq "NSE F&O +NIFTY 29 Dec 2026 future +65 +0 +30 +35 " <<<"$text" || { echo "no trade in: $text"; exit 1; }

step "the margins follow the positions"
expect web core "warning +Margins +2 clients on 24 Dec 2026; not complete for 2 of them, such as C1, C2"
text=$(compose exec -T web app margin C1)
for line in "with nsccl.20261224.i01.spn" "Total margin +52500.00" "Some positions of this client are missing"; do
    grep -Eq "$line" <<<"$text" || { echo "no $line in: $text"; exit 1; }
done
refuses "core: nobody with positions has the code C9" compose exec -T web app margin C9

step "a limit that is broken has one alert"
printf 'client,broker_account,segment,margin_used_percent,loss_percent,gross_exposure,net_exposure,position,%s\n%s\n' \
    open_interest,delta_open_interest,warn_percent ,,,,,,,30,,, > "$work/shares/day-files/limits.csv"
refuses "Limits .*loaded 1 of 1 lines" compose exec -T intake app load-day 2026-12-24
expect web core "ok +Alerts +2 breaches and 2 warnings are open"
alerts=$(compose exec -T web app alerts)
grep -Eq "C1 +breach +NSE F&O NIFTY 29 Dec 2026 future: 35 bought, limit 30" <<<"$alerts" ||
    { echo "no alert of C1 in: $alerts"; exit 1; }

step "a limit that is set on the pages has its alert at once, and the change is written down"
pages=http://127.0.0.1:18080/api
line='{"client": "C1", "open_interest": "10", "warn_percent": "80"}'
ask -X PUT --json "{\"was\": null, \"now\": $line}" "$pages/limits" | grep -qx '{}'
found=""
for _ in $(seq 20); do
    if ask "$pages/alerts" | grep -q '"kind":"Open interest in one underlying","severity":"breach"'; then found=yes; break; fi
    sleep 0.1
done
[ -n "$found" ] || { echo "no alert of the new limit in: $(ask "$pages/alerts")"; exit 1; }
ask "$pages/audit?action=limits." | grep -q '"action":"limits.set","action_name":"Limits set","subject":"C1"'

step "a stock that the desk bans is watched"
printf 'symbol\nNIFTY\n' > "$work/shares/day-files/own-bans.csv"
printf 'client,broker_account,index,net_crore,gross_crore,end_of_day_net_crore,%s\nC8,,,100,,,\n' \
    end_of_day_gross_crore > "$work/shares/day-files/index-limits.csv"
refuses "Stocks banned by the desk .*loaded" compose exec -T intake app load-day 2026-12-24
expect web core "warning +Banned stocks +1 banned, 0 near a ban; no list of the exchange is loaded"
expect web core "warning +Own limits for index options +.*first client C8"
alerts=$(compose exec -T web app alerts)
grep -Eq "C1 +warning +NIFTY is banned by the desk: 35 bought in futures, up to 65 allowed" <<<"$alerts" ||
    { echo "no ban of C1 in: $alerts"; exit 1; }

step "a rule of the desk finds what it is about"
cat > "$work/shares/day-files/rules.csv" <<E
name,figure,condition,severity,clients,broker_accounts,underlyings,message
Too many futures,position_quantity,>= 65,breach,C2 C9,,NIFTY,Call the client
E
refuses "Rules of the desk .*loaded 1 of 1 lines" compose exec -T intake app load-day 2026-12-24
expect web core "warning +Rules +they name 2 things that nobody knows, first client C2"
expect web core "warning +Trades between clients +0 today; 2 trades have no number of the exchange"
expect web core "ok +Alerts +5 breaches and 3 warnings are open"
alerts=$(compose exec -T web app alerts)
grep -Eq "C2 +breach +Too many futures: .*Call the client" <<<"$alerts" ||
    { echo "no alert of the rule in: $alerts"; exit 1; }

# nobody runs a command for this one, and it is looked for further below because it takes some seconds
sed -i "s/C2 C9/C2/" "$work/shares/day-files/rules.csv"

step "updating the database again changes nothing, and no log shows a password"
compose run --rm --no-deps -e APP_LOG_LEVEL=trace migrate > "$work/migrate.log" 2>&1
for text in "$work/migrate.log" <(compose logs 2>&1); do
    if grep -E "Smoke-[0-9a-f]{16}" "$text"; then exit 1; fi
done

step "the programs' login cannot change the schema, and needs its password"
sql() { compose exec -T -e PGPASSWORD="$1" db psql -U app -d app -c "CREATE TABLE trades.x (a int)"; }
refuses "permission denied for schema trades" sql "$(cat "$work/db_app_password")"
refuses "password authentication failed" sql wrong

step "every line of the logs has its fields"
for role in migrate core intake web backup; do
    compose logs --no-log-prefix "$role" | python3 -c '
import json, sys
count = 0
for line in sys.stdin:
    fields = json.loads(line)
    missing = {"timestamp", "level", "service", "version", "environment", "trace_id", "event", "message"} - fields.keys()
    if missing or fields["service"] != sys.argv[1]:
        sys.exit(f"{missing} missing or another service: {line}")
    count += 1
sys.exit(None if count else "no lines")
' "$role"
done

step "a list that was replaced has been loaded by itself"
expect web core "warning +Rules +they name 1 things that nobody knows, first client C2"
expect web intake "Files of .*its contracts are missing"

step "the database is copied, and a copy has been restored to try it"
expect web intake "warning +Backup +copied at .*they are on this server"
expect web intake "ok +Test of the backup +at .*its [0-9]+ lines were read"

step "a mistyped setting and a second core are refused"
refuses "unknown setting APP_FEED_NSCEM" docker run --rm -e APP_FEED_NSCEM=x app:local core
refuses "another program already answers" compose run --rm --no-deps core

step "a share that is not connected is a failure"
APP_FOLDERS=backoffice=local,oms-1=share compose up -d --no-deps --no-build intake >/dev/null 2>&1
expect web intake "failed +Folder oms-1 +the share is not connected"
expect web intake "ok +Folder backoffice"

step "the database goes away and comes back while core keeps receiving"
compose stop db >/dev/null 2>&1
expect web core "failed +Database +is not running"
received=$(packets)
sleep 1
[ "$(packets)" -gt "$received" ]
compose start db >/dev/null 2>&1
expect web core "ok +Database +connected"

step "core that crashes is started again"
expect web core "ok +Saved prices +as of"
before=$(docker inspect -f '{{.State.Pid}}' smoke-core-1)
if [ "$(id -u)" -eq 0 ]; then kill -9 "$before"; else sudo kill -9 "$before"; fi
expect web core "MCX prices +receiving"
expect web core "ok +Positions +24 Dec 2026: positions 2, clients 2, trades 2"
[ "$(docker inspect -f '{{.State.Pid}}' smoke-core-1)" != "$before" ]
expect web core "ok +Alerts +5 breaches and 3 warnings are open"
[ "$(compose exec -T web app alerts)" = "$alerts" ] || { echo "the alerts are other ones after the restart"; exit 1; }

step "every program stops cleanly when asked"
start=$SECONDS
compose stop core intake web >/dev/null 2>&1
[ $((SECONDS - start)) -le 8 ] || { echo "stopping took $((SECONDS - start)) seconds"; exit 1; }
for role in core intake web; do
    code=$(docker inspect -f '{{.State.ExitCode}}' "smoke-$role-1")
    [ "$code" -eq 0 ] || { echo "$role ended with $code"; exit 1; }
done

step "the database is lost and comes back from the copies, with everything up to the end"
refuses "the database is running" compose run --rm restore
compose down --timeout 20 >/dev/null 2>&1
docker volume rm smoke_db-data >/dev/null
text=$(compose run --rm restore 2>&1) || { echo "$text"; exit 1; }
# without waiting for good health: the files of today are missing, which counts as a failure once a day was loaded
compose up -d --no-build >/dev/null 2>&1
expect web core "ok +Positions +24 Dec 2026: positions 2, clients 2, trades 2"
expect web core "ok +Alerts +5 breaches and 3 warnings are open"
ask --json "$credentials" http://127.0.0.1:18080/api/session | grep -q '"username":"smoke"'

step "done"
