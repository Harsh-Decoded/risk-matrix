# Preparing the Linux server

Nothing here has been tried on the real server yet, because it does not exist. The steps were tested on a cloud machine
with test packets.

## What it needs

- 64-bit Linux with Docker Engine and the Compose plugin. Docker Desktop is fine for a first look without prices.
- A network card on the office network that carries NSE and BSE prices, and one on the MCX line.
- Outgoing internet access to the NSE, BSE and MCX download sites.
- A starting size of 8 cores, 32 GB of memory and 500 GB of SSD. This is an estimate.

## Steps

1. Allow a large receive buffer, or prices are lost at the open:

   ```sh
   sudo cp deploy/host/90-riskmatrix.conf /etc/sysctl.d/ && sudo sysctl --system
   ```

2. Keep the server's clock right with a time service such as chrony.
3. Run `deploy/setup.sh`. Fill in the feeds in `deploy/.env`, each with the address of the network card its line is on.
4. Connect the office shares on the server itself, for example with `mount.cifs` and a credentials file that only root
   can read. Put each below `RMX_SHARES_DIR` and name it in `RMX_FOLDERS`. RiskMatrix reads them and never writes.
5. Start:

   ```sh
   cd deploy && docker compose up -d --build
   ```

## Is it working?

```sh
docker compose exec core riskmatrix status core
```

During trading hours every feed should say `ok … receiving`.

| It says | Meaning |
|---|---|
| `waiting … listening, no packet yet` | The line is joined but silent. Outside trading hours this is normal. Otherwise check the group, the port, the card, the server's firewall, and `rp_filter` on the card of a leased line. |
| `failed … no network card of this server has the address …` | The part after `@` is not an address of this server. |
| `warning … receive buffer is …` | Step 1 is missing. |
| `warning … packets lost` | The server could not keep up. Prices were missed. |
| `failed … the share is not connected on this server` | The folder exists, but the other machine's share is not mounted on it. |
| `failed … does not answer for … seconds` | The other machine is off or its share hangs. |

Logs: `docker compose logs -f core`.

## Updating

```sh
git pull && cd deploy && docker compose up -d --build
```

Update core only outside trading hours: prices, margins and limits stand still while it restarts. The database schema
moves forward only, so going back to an older version needs a backup taken before the update.
