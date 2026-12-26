-- Managed by metrial (rendered by the panel). Manual changes are overwritten.
-- Sender guard (docs/mail.md#who-may-send-as-a-domain): mail submitted on this server must not use,
-- in From, Sender or the envelope sender, a domain hosted here that belongs to another customer
-- than the one submitting it: OpenDKIM would sign it and SPF would pass. The submitter is
--   * a logged-in mailbox: the owner of the login's domain;
--   * sendmail (Postfix pickup): the owner of the envelope sender (Postfix lets a site's Linux
--     user only use its own domains: local_login_sender_maps). Postfix's Received header is not
--     visible to milters, so one in the message is the sender's own and is never read;
--   * SMTP without login from this machine: the Linux user that owns the client socket.
-- Mail from elsewhere is not looked at.
local logger = require "rspamd_logger"
local rspamd_util = require "rspamd_util"
local ucl = require "ucl"

local POLICY = "@POLICY@"
-- Server ports a local client can be connected to.
local SMTP_PORTS = { [25] = true, [465] = true, [587] = true, [2525] = true }
local V4_PREFIX = "00000000000000000000ffff"
local V6_LOOPBACK = "00000000000000000000000000000001"

local function read(path)
  local f = io.open(path, "r")
  if not f then return nil end
  local s = f:read("*a")
  f:close()
  return s
end

local function norm(domain)
  return (string.lower(domain or ""):gsub("%.+$", ""))
end

local MAILNAME = norm(((read("/etc/mailname") or ""):match("%S+")))

local senders, stamp = nil, nil

local function refresh()
  local err, st = rspamd_util.stat(POLICY)
  if err or not st then return end
  local now = tostring(st.mtime) .. ":" .. tostring(st.size)
  if now == stamp then return end
  local parser = ucl.parser()
  if not parser:parse_file(POLICY) then return end
  local obj = parser:get_object()
  if type(obj) ~= "table" then return end
  senders = type(obj.senders) == "table" and obj.senders or nil
  stamp = now
end

-- ------------------------------------------------------------ domains a message claims

-- Index of the character closing the quoted string or comment that opens at `i`, or nil.
local function closing(v, i)
  local quote = v:sub(i, i) == '"'
  local depth, j = 1, i + 1
  while j <= #v do
    local c = v:sub(j, j)
    if c == "\\" then
      j = j + 1
    elseif quote and c == '"' then
      return j
    elseif not quote and c == "(" then
      depth = depth + 1
    elseif not quote and c == ")" then
      depth = depth - 1
      if depth == 0 then return j end
    end
    j = j + 1
  end
  return nil
end

-- A header value without its comments and quoted strings (display names, quoted local parts).
-- What is not properly closed stays in.
local function bare(v)
  local out, i = {}, 1
  while i <= #v do
    local c = v:sub(i, i)
    local j = (c == '"' or c == "(") and closing(v, i)
    if j then
      out[#out + 1] = " "
      i = j + 1
    elseif c == "\\" then
      out[#out + 1] = v:sub(i, i + 1)
      i = i + 2
    else
      out[#out + 1] = c
      i = i + 1
    end
  end
  return table.concat(out)
end

-- Every domain the From, Sender and envelope addresses name, however they are written: what
-- rspamd parsed, and every `@domain` left in the raw headers.
local function claimed(task)
  local set = {}
  local function add(d)
    d = norm(d)
    if d ~= "" then set[d] = true end
  end
  for _, kind in ipairs({ "smtp", "mime" }) do
    for _, a in ipairs(task:get_from(kind) or {}) do add(a.domain) end
  end
  for _, name in ipairs({ "From", "Sender" }) do
    for _, h in ipairs(task:get_header_full(name) or {}) do
      local v = bare((tostring(h.value or ""):gsub("[\r\n\t]", " ")))
      v = v:gsub("%s*@%s*", "@"):gsub("%s*%.%s*", ".")
      for d in v:gmatch('@([^%s@<>,;:%[%]%(%)"\\]+)') do add(d) end
    end
  end
  return set
end

-- ------------------------------------------------------------ who is on this machine

-- An address as 32 hex digits (IPv4 as its v4-mapped form), or nil.
local function ip_key(s)
  local function v4(x)
    local a, b, c, d = x:match("^(%d+)%.(%d+)%.(%d+)%.(%d+)$")
    if not a then return nil end
    return string.format("%02x%02x%02x%02x", a, b, c, d)
  end
  s = string.lower((s or ""):gsub("%%.*$", ""))
  if v4(s) then return V4_PREFIX .. v4(s) end
  if not s:find(":", 1, true) then return nil end
  local head, last = s:match("^(.*:)([%d%.]+)$")
  if head and last:find(".", 1, true) then
    local h = v4(last)
    if not h then return nil end
    s = head .. h:sub(1, 4) .. ":" .. h:sub(5, 8)
  end
  local function groups(part)
    local out = {}
    for g in part:gmatch("[^:]+") do
      if not g:match("^%x%x?%x?%x?$") then return nil end
      out[#out + 1] = string.rep("0", 4 - #g) .. g
    end
    return out
  end
  local left, right = s:match("^(.-)::(.*)$")
  local a, b
  if left then
    a, b = groups(left), groups(right)
  else
    a, b = groups(s), {}
  end
  if not a or not b or #a + #b > 8 or (not left and #a ~= 8) then return nil end
  return table.concat(a) .. string.rep("0000", 8 - #a - #b) .. table.concat(b)
end

-- The same from /proc/net/tcp{,6}: every 32-bit word there is in host (little-endian) order.
local function proc_key(hex)
  local out = {}
  for a, b, c, d in hex:gmatch("(%x%x)(%x%x)(%x%x)(%x%x)") do out[#out + 1] = d .. c .. b .. a end
  local key = string.lower(table.concat(out))
  if #key == 8 then return V4_PREFIX .. key end
  return key
end

-- Whether the address is one of this machine's own (loopback or configured on an interface).
local function own_address(key)
  if key == V6_LOOPBACK or key:sub(1, 26) == V4_PREFIX .. "7f" then return true end
  for hex in ((read("/proc/net/if_inet6") or "")):gmatch("(%x+)%s+%x+%s+%x+%s+%x+%s+%x+%s+%S+") do
    if string.lower(hex) == key then return true end
  end
  local last
  for line in ((read("/proc/net/fib_trie") or "")):gmatch("[^\n]+") do
    local ip = line:match("|%-%- (%d+%.%d+%.%d+%.%d+)")
    if ip then
      last = ip
    elseif last and line:find("/32 host LOCAL", 1, true) and ip_key(last) == key then
      return true
    end
  end
  return false
end

-- The uid owning the client end of the connection from `key`:`port` to an SMTP port; "gone" when
-- no process holds that socket any more; nil when the socket tables cannot be read.
local function socket_owner(key, port)
  -- The tables are not read atomically: look again before saying nobody holds the socket.
  for _ = 1, 3 do
    local readable = false
    for _, path in ipairs({ "/proc/net/tcp", "/proc/net/tcp6" }) do
      local text = read(path)
      if text then
        readable = true
        for laddr, lport, rport, uid, inode in text:gmatch(
          "%d+: (%x+):(%x+) %x+:(%x+) %x+ %x+:%x+ %x+:%x+ %x+%s+(%d+)%s+%d+%s+(%d+)") do
          -- A closed socket (orphaned, TIME_WAIT) has inode 0 and shows uid 0.
          if tonumber(lport, 16) == port and SMTP_PORTS[tonumber(rport, 16)] and inode ~= "0"
              and proc_key(laddr) == key then
            return tonumber(uid)
          end
        end
      end
    end
    if not readable then return nil end
  end
  return "gone"
end

-- The account of a uid; a subordinate uid (rootless containers) belongs to its owner.
local function account_of(uid)
  local passwd = "\n" .. (read("/etc/passwd") or "")
  local function name_of(id)
    for name, u in passwd:gmatch("\n([^:\n]+):[^:\n]*:(%d+):") do
      if tonumber(u) == id then return name end
    end
  end
  local name = name_of(uid)
  if name then return name end
  for owner, start, count in ((read("/etc/subuid") or "")):gmatch("([^:\n]+):(%d+):(%d+)") do
    if uid >= tonumber(start) and uid < tonumber(start) + tonumber(count) then
      return tonumber(owner) and name_of(tonumber(owner)) or owner
    end
  end
  return nil
end

-- The client's address and port as Postfix reported them (the `IP` request header carries the
-- port also for IPv6, where the parsed address does not).
local function client(task)
  local header = tostring(task:get_request_header("IP") or "")
  local ip, port = header:match("^%[(.*)%]:(%d+)$")
  if not ip then ip, port = header:match("^([%d%.]+):(%d+)$") end
  if not ip then
    local addr = task:get_from_ip()
    if addr and addr:is_valid() then ip, port = addr:to_string(), addr:get_port() end
  end
  return ip, tonumber(port) or 0
end

-- ------------------------------------------------------------ the decision

-- The submitter: `owner` (a customer id, 0 = the platform) of a customer; "gone" for a local
-- client that already closed its connection; nil for mail that is not restricted (from outside,
-- system users, or nobody we can name: the latter is logged).
local function submitter(task)
  local domains, users = senders.domains or {}, senders.users or {}
  local function site_user(name)
    if not name:match("^m%d+$") then return nil end
    if users[name] == nil then
      logger.warnx(task, "metrial sender: Linux user %s is in no subscription, not checked", name)
    end
    return users[name]
  end

  local login = task:get_user()
  if login then
    local domain = norm((tostring(login):gsub("%*.*$", "")):match("@([^@]+)$"))
    if domains[domain] == nil then
      logger.warnx(task, "metrial sender: login %s is of no hosted domain, not checked", login)
    end
    return domains[domain]
  end

  local tag = task:get_request_header("MTA-Name")
  if tag and tostring(tag) == "LOCAL" then
    local from = (task:get_from("smtp") or {})[1]
    if not from then return nil end
    local domain = norm(from.domain)
    if domain == norm(senders.host) or domain == MAILNAME then
      return site_user(string.lower(from.user or ""))
    end
    return domains[domain]
  end

  local ip, port = client(task)
  local key = ip and ip_key(ip)
  if not key or not own_address(key) then return nil end
  local uid = port > 0 and socket_owner(key, port) or nil
  if uid == "gone" then return "gone" end
  local name = uid and account_of(uid)
  if not name then
    logger.warnx(task, "metrial sender: cannot tell who connected from %s port %s, not checked",
      ip, port)
    return nil
  end
  return site_user(name)
end

local function check(task)
  refresh()
  if not senders then return end
  local domains, host = senders.domains or {}, norm(senders.host)
  local hosted = {}
  for d in pairs(claimed(task)) do
    if d ~= host and domains[d] ~= nil then hosted[#hosted + 1] = d end
  end
  if #hosted == 0 then return end
  local who = submitter(task)
  if who == nil then return end
  table.sort(hosted)
  if who == "gone" then
    logger.warnx(task, "metrial sender: local client left before the check, deferred %s", hosted[1])
    task:set_pre_result("soft reject",
      "Cannot verify who is sending: keep the connection open until the reply",
      "metrial_sender", nil, 100)
    return
  end
  for _, d in ipairs(hosted) do
    if domains[d] ~= who then
      logger.warnx(task, "metrial sender: refused %s, a domain of another account", d)
      task:set_pre_result("reject",
        "Sending as " .. d .. " is not allowed: the domain belongs to another account on this server",
        "metrial_sender", nil, 100)
      return
    end
  end
end

rspamd_config:register_symbol({
  name = "METRIAL_SENDER",
  type = "prefilter",
  priority = 10,
  flags = "empty,nostat",
  -- A score (none) and a group: rspamd lists the symbol, which is how `metrial doctor` sees it.
  score = 0.0,
  group = "metrial",
  description = "metrial: sender domain belongs to another account",
  callback = check,
})
