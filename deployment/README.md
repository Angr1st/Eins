# Native NixOS deployment on Hostinger

Eins uses native systemd services, Nginx, and Cloudflare Tunnel. No containers
or public HTTP listener are needed. This follows the existing Square deployment:
build a Linux release outside the Nix sandbox, then package it with
`autoPatchelfHook` so the server uses NixOS's loader and libraries. The host's
NixOS channel supplies Nginx and cloudflared.

| Unit | Listener | Purpose |
| --- | --- | --- |
| `eins` | `127.0.0.1:8080` | Rust game API and SSE |
| `eins-web` | `127.0.0.1:8082` | Static website and `/api/*` proxy |
| `eins-bot` | `127.0.0.1:8085` | Bot players and strategy list (local only) |
| `eins-tunnel` | `127.0.0.1:20243` | Tunnel metrics, not the website |

These avoid the existing Grocer ports 4000/20241 and Square ports 8090/20242.
Confirm availability before activation. The module does not modify their
services, directories, credentials, routes, or firewall settings. All four
Eins services run as non-root dynamic users.

`package.nix` packages the server and bot binaries separately and `web.nix` packages only the
compiled website, so a website-only update changes just the `eins-web` Nginx
root and leaves the game server running. Nginx serves `.webmanifest` as
`application/manifest+json`; `index.html` links it with
`crossorigin="use-credentials"` so browsers send the Access cookie when fetching it.

## Current deployment

First deployed on 9 November 2026 at **https://eins.angr1st.com**, restricted through
Cloudflare Access to **Torben and Alina**. Email OTP is the only login method,
sessions last 24 hours, and there is no bypass policy. The tunnel validates the
Eins Access application's JWT before forwarding requests to the origin.

- Release: `96002a67c346-archive-10f65551e556` (server and website from master
  `96002a67c3461e2062a6b27364a1704af5f8943e`), NixOS generation 22.
- Archive SHA256: `10f65551e55693ff93ba16556ac65a284b4ba8fe6ab86419788b81a016c36973`.
- Active release: `/opt/eins/current`, a real directory holding the live
  `deployment/` and the verbatim archive in `archive/`. Release record:
  `/opt/eins/deployed-release`; staged copy under `/opt/eins/releases/`.
- Tunnel: `eins-hostinger`, ID `fa206955-46a7-4ac1-a2af-0bffbef432bc`.
- Access application: `Eins`, ID `78fb8f7b-06ef-42e0-b58c-7ed882c8ea51`.
- Host configuration backup: `/etc/nixos/configuration-before-eins.nix`.

Generation 22 predates the bot service. The next full release needs both native
binaries and `strategies.json`. The bot reads the file from the Nix store so
it needs no access to the private tunnel credential directory.

On 27 December 2026 (generation 22) both the server and the website were
updated to release `96002a67c346-archive-10f65551e556`, which fixes the
serde_json advisories RUSTSEC-2026-0649, -0650 and -0659 (server binary
SHA256 `43cb10d2…`, built with serde_json 1.0.157) and url RUSTSEC-2026-0592
(website). Nobody was playing at the switch. Packages:

- System: `/nix/store/gb4czqzax54iwy2v3h4v816advznvb7s-nixos-system-nixos-26.05.16219.d2459b10f99a`
- Server: `/nix/store/1zw60d1lc3r16x3w5wkyy324x5241fyg-eins-0.1.0`
- Web: `/nix/store/4q6qxnm9gmzjigzxd1psh3q8g1yilwwm-eins-web-96002a67c346`

A build comparison against `/run/current-system` showed only `eins.service`,
`eins-web.service`, their packages and the Eins Nginx configuration changing,
and the switch restarted only those two units. The tunnel, Grocer, Square,
Mellow and Prescience units kept their PIDs; there were no failed units. Origin
health, all served website files, MIME types, loopback-only listeners, the
unchanged firewall, and Access redirects for anonymous requests were verified.
A signed-in browser session and a two-player game were not checked.

Rollback: restore `/opt/eins/releases/93f55e9ea5b4-archive-169789ea0336` to
`/opt/eins/current` as a real directory and run `nixos-rebuild switch`; this
restarts both `eins` and `eins-web` and returns the server to serde_json
1.0.154. Releases from `97173295ec12…` and earlier use the pre-split packaging.
The original release is at `/opt/eins/current.before-ebcf900`.

Browser tabs opened before a website update still reference the previous asset
hashes, which then return 404; reload them. No authenticated browser check of
the current assets has been made: agent threads cannot sign in through Access. A direct-IP probe from an independent external network is also
still needed; the orb's outbound proxy makes that test inconclusive. All origin
listeners were verified as loopback-only and the firewall unchanged.

An explicit Cloudflare cache-bypass rule for this hostname's `/api/*` has **not**
been added: the deployment credential lacks ruleset permissions. Nginx sends
`Cache-Control: no-store`; the default cache behavior excludes these API paths.
Before introducing custom caching, add a bypass rule matching
`http.host eq "eins.angr1st.com" and starts_with(http.request.uri.path, "/api/")`.
The authenticated edge cache behavior has not yet been checked.

## Build a release

Use an x86_64 Linux build machine (such as an orb), the Rust version in
`mise.toml`, Trunk 0.22.1, and the `wasm32-unknown-unknown` target. The
[web README](../eins_web/README.md) describes tool installation. From the root:

```sh copy Copy Build Command
mise exec -- bash deployment/build.sh
```

This creates ignored `deployment/bundle/` containing both native executables, the strategies and
the compiled website. It does not contact the VPS. Trunk may download
wasm-bindgen and wasm-opt; this is why the build runs outside Nix's sandbox.
Builds should use the reviewed source revision; keep its revision and bundle
together when staging a release. Build on the same architecture as the VPS.

## First installation (after deployment approval)

The shared VPS is `root@187.126.31.101`, running NixOS 26.05. Preserve
`/etc/nixos/configuration.nix`, including Hostinger's boot/network/SSH settings
and the imports for `/opt/grocer/source/deployment/nixos.nix` and
`/opt/square/current/deployment/nixos.nix`, plus the existing Mellow module.
Do not replace that file with an Eins-only configuration.

1. Coordinate with other deployments: `nixos-rebuild switch` activates the
   **whole host**, not just Eins. Check for other rebuilds and staged app changes.
2. Transfer `deployment/nixos.nix`, `deployment/package.nix`,
   `deployment/web.nix`, and the generated
   `deployment/bundle/` into `/opt/eins/releases/<revision>/deployment/` using
   pinned-host-key SSH. Never disable SSH host-key checking. Credentials from
   other Amp projects are not automatically available in this project.
3. Build the staged package on the VPS before activation:

   ```sh copy Copy Package Build
   nix-build --no-out-link -E 'with import <nixpkgs> {}; callPackage /opt/eins/releases/REVISION/deployment/package.nix { binary = "eins_server"; }'
   nix-build --no-out-link -E 'with import <nixpkgs> {}; callPackage /opt/eins/releases/REVISION/deployment/package.nix { binary = "eins_bot"; }'
   nix-build --no-out-link -E 'with import <nixpkgs> {}; callPackage /opt/eins/releases/REVISION/deployment/web.nix {}'
   ```

   Replace `REVISION` with the staged revision. Keep the resulting Nix store paths
   and source revision for rollback.
4. Install the staged release at `/opt/eins/current` as a **real directory**.
   Preserve any previous release separately. Add
   `/opt/eins/current/deployment/nixos.nix` to the host's existing `imports` list.
   Back up the current host configuration before editing it.
5. Configure a **separate** remotely managed Cloudflared tunnel, named
   `eins-hostinger`. Do not modify the Grocer or Square tunnels. Store only its
   connector token at `/etc/eins/tunnel-token` (root-owned, mode 0600; parent
   directory mode 0700). Keep it outside Git and the world-readable Nix store.
   systemd passes it to cloudflared through `LoadCredential`; do not put its
   value in Nix configuration, command arguments, or chat.
6. Configure the approved hostname `eins.angr1st.com`:
   - Published route: all paths → **`http://127.0.0.1:8082`**.
   - Final ingress rule: **`http_status:404`**.
   - DNS: proxied CNAME to the new tunnel's `<UUID>.cfargotunnel.com`.
   - Require HTTPS at Cloudflare. Bypass caching for `/api/*`; do not apply
     Cache Everything or response buffering to the SSE endpoint.
   - Do not create an A/AAAA record pointing the hostname to the VPS.
7. With approval to activate the shared host:

   ```sh copy Copy Activation Commands
   nixos-rebuild build
   nixos-rebuild switch
   systemctl is-active eins eins-web eins-tunnel grocer grocer-tunnel square square-tunnel
   curl --fail http://127.0.0.1:8082/api/health
   ```

The health response must be `{"status":"Ready"}`. Retain the existing
firewall: no inbound 80/443/8080/8082/20243 rules are needed. Cloudflared needs
outbound DNS and TCP/UDP 7844; the existing tunnels already use that transport.
Keep SSH and Hostinger console access intact.

## Player access

The current deployment uses the restricted policy described above. Keep it
unless the owner explicitly authorizes a policy change.

**Tunnel-only origin access is not private player access.** Without Cloudflare
Access, anyone with the public hostname can register and play, but cannot bypass
Cloudflare by connecting directly to the VPS IP.

For approved players only, create a separate Cloudflare Access application and
explicit allow policy **before publishing the hostname**. Enable origin Access
JWT validation in this tunnel route using the team's name and the Eins
application's audience. Do not reuse another application's audience or change
Grocer/Square policies. Browser players log in through Access; the terminal
client does not implement Access login. Without Access, it can connect using
`eins_client https://eins.angr1st.com/api`.

## Verification and updates

- Check `ss -ltnp`: Eins listeners must be on `127.0.0.1`, not `0.0.0.0` or
  `[::]`. Verify direct-IP access fails from another machine on both public IPv4
  and IPv6, including HTTPS with the Eins hostname/SNI directed to the VPS IP.
- Check the HTTPS site's `/api/health`, `.wasm` MIME type (`application/wasm`),
  `/manifest.webmanifest` MIME type (`application/manifest+json`), and
  two-player gameplay. SSE at `/api/events` must update the other player
  without reloads. Nginx forwards the `code` header and strips `/api/`.
- Verify Grocer, Square, and Mellow remain healthy after every whole-system switch.
- In a maintenance window, stopping **only** `eins-tunnel` should make uncached
  public API requests fail while loopback health remains good; then restart it.
- Stage/build each update before replacing `/opt/eins/current`, preserve the
  previous directory, coordinate, and repeat the build/switch/health checks.
  If activation fails, restore the previous Eins directory/configuration and
  rebuild. Do not blindly run a whole-system rollback: it can undo another
  app's deployment. Never restore Grocer/Square data as part of an Eins rollback.

### Website-only updates

When only `eins_web` changed, keep the deployed `bundle/eins_server` and replace
only `bundle/public/`. Before switching, build with `nixos-rebuild build` and
compare the result with `/run/current-system`: `eins.service` must be
byte-identical and only `eins-web.service` may change. The switch then restarts
only Nginx; open SSE connections drop briefly and the browser reconnects.

Production adopted this directory's server-only `package.nix` in generation 14,
so website-only updates no longer change the server's store path. Changing the
server binary still restarts `eins`; schedule that like a server update.

**Restarting Eins ends every game and player session.** State is in memory;
there is no game database or persistent volume. NixOS rollback does not recover
games. Schedule updates when nobody is playing. Tunnel restarts disconnect SSE;
the browser reconnects automatically without requiring an API restart.
