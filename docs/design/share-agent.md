# Design: a server agent for file shares (plan item E9)

Status: **designed, not built.** It needs a Windows file server with SMB shares and
domain accounts to develop and test against, which this work could not run.

## Problem

Network drives are scanned and watched by every client (`include_extra`), which is slow
over SMB, misses changes when the watch drops, and multiplies load on the file server.

## Shape

- **QuickFind Share agent**, the same service binary as E7 running on the file server
  with `-share-agent`. It indexes the local folders behind each share it is told about and
  follows them with the NTFS change journal (P1) instead of a remote watch.
- **Clients** learn about agents from the `ShareAgents` policy (a list of
  `\\server` names). For a path under `\\server\share`, the app asks the agent instead of
  scanning; for every other share it behaves as today.
- **Transport:** HTTPS on a configurable port (default 7443) with Windows authentication
  (Negotiate/Kerberos), so the agent knows the caller's domain identity without its own
  accounts. The agent's certificate comes from the company's PKI; clients verify it as
  usual. Plain HTTP is not offered.
- **Paths** in replies use the UNC form the client asked about (`\\server\share\...`),
  mapped from the local path by the share's definition (`NetShareGetInfo`).

## Permission trimming

The agent obtains the caller's token from the Kerberos logon (`LogonUser`-free, via the
HTTP server's impersonation), then trims exactly as E7 does: by folder, `AccessCheck` for
`FILE_LIST_DIRECTORY`, cached per (SID, folder), cleared on security changes. Share
permissions are checked too (`NetShareGetInfo` level 502 descriptor), because a user can
have NTFS rights but no share access.

## Client behaviour

- Results from an agent merge into the normal list; a small marker shows they came from
  the server.
- When an agent does not answer within 2 seconds, the client says so once in the status
  line and leaves those results out; it does not fall back to scanning the share, which is
  the load this item removes.
- Content search (F1) over share results runs on the client, which opens each file as
  the user.

## Policies (ADMX)

- `ShareAgents`: list of servers that run the agent.
- `ShareAgentPort`: port, default 7443.
- `ScanNetworkDrives`: off by default once agents are listed.

## Risks

- Trimming leaks are the main risk, as in E7, and share the same test suite.
- The agent is reachable over the network: it accepts only authenticated requests, limits
  request size and rate per user, and logs denied requests to the Windows Event Log.

## Work, in order (after E7, which it reuses)

1. HTTP listener with Negotiate authentication and impersonation.
2. Share discovery and UNC mapping.
3. Client policy, merging and the "server did not answer" path.
4. Event Log entries and rate limits.
5. Test on a domain with a 10-million-file share.
