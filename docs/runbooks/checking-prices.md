# Checking prices

All commands run in `infra/` on the server.

## What does core hold now?

```sh
docker compose exec core app show-prices NIFTY 2026-12-29   # futures and options of that expiry
docker compose exec core app show-prices RELIANCE           # the shares
```

| Column | Meaning |
|---|---|
| Last, Traded | The last trade. `earlier` means that the contract has not traded today and the price is of an earlier day. |
| Official close | Today's, once the exchange has announced it. |
| Volatility, From | `last trade` is the option's own. `yesterday's close` is used until it trades, and `at the money` when neither works. |
| Theta, Vega | For one calendar day, and for one point of volatility. |
| Theoretical | What the option is worth at this volatility and the present price of its underlying. |

An option without Greeks has the reason in the column From.

## Does a line give the same prices as the exchange's files?

1. Record one line for a whole session, from before the open until after the closing prices, about 45 minutes after the
   close. `eth1` is the network card of the line, group and port are those in `infra/.env`:

   ```sh
   sudo tcpdump -i eth1 -s 0 -w nsefo.pcap udp and dst host 233.252.0.1 and port 34330
   ```

2. Load that day, and the next trading day, which brings the closing prices of the recorded one:
   [loading-a-day.md](loading-a-day.md).
3. Compare. The segment is NSECM, NSEFO, NSECD, BSECM, BSEFO or MCX:

   ```sh
   docker compose run --rm --no-deps -v "$PWD/nsefo.pcap:/recording.pcap:ro" core check-recording NSEFO /recording.pcap
   ```

It is good when no message was unreadable and every official close equals the file. Last trades may differ a little,
because the exchanges calculate most closing prices from the trades of the last half hour. A price more than 1% away needs
a look: a contract that trades rarely can be that far from its closing price, one that trades often cannot.

A recording holds the exchange's data, which its licence keeps from being passed on. Do not put it into this repository.
