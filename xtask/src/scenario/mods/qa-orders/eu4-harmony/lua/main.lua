-- QA orders, a test mod of the extension-actions scenario (docs/dev-tools.md).
-- Drives live extension army actions and verifies paused refusal, follower
-- propagation, OwnGuard signal suppression, peer extension route_by handoff,
-- and player override via on_army_ordered.

local tag = nil
local leader_id = nil
local follower_id = nil
local done = {}
local ordered = {}

local function check(name, fn)
  local ok, passed, why = pcall(fn)
  if ok and passed then
    log("qa-orders ok " .. name)
  else
    log("qa-orders FAIL " .. name .. ": " .. tostring(ok and why or passed))
  end
end

local function scope()
  return { country = tag }
end

local function has_flag(game, name)
  local state = game.script.flag(scope(), name)
  return state ~= nil and state.set == true
end

local function set_flag(game, name)
  game.script.set_flag(scope(), name)
end

local function var_int(game, name)
  local state = game.script.variable(scope(), name)
  if not state or not state.set then
    return nil
  end
  return math.floor(state.value + 0.5)
end

local function has_blocked(army, reason)
  if not army or not army.blocked then
    return false
  end
  for _, b in ipairs(army.blocked) do
    if b == reason then
      return true
    end
  end
  return false
end

local function route_ends_at(army, prov)
  return army ~= nil and army.route ~= nil and #army.route > 0 and army.route[#army.route] == prov
end

local function ordered_contains(id)
  for _, seen in ipairs(ordered) do
    if seen == id then
      return true
    end
  end
  return false
end

local function run_p1(game)
  check("paused_refused", function()
    local origin = var_int(game, "qa_ord_origin")
    local dest_a = var_int(game, "qa_ord_dest_a")
    if not origin or not dest_a then
      return false, "missing origin or dest_a variables"
    end
    for _, a in ipairs(game.army.list()) do
      if a.kind == "army" and a.province == origin then
        if has_blocked(a, "attached") then
          follower_id = a.id
        elseif #a.blocked == 0 then
          leader_id = a.id
        end
      end
    end
    if not leader_id or not follower_id then
      return false, "could not locate unblocked leader and attached follower at " .. tostring(origin)
    end
    local r1, e1 = game.army.route_to(leader_id, dest_a)
    local _, e2 = game.army.move(leader_id, dest_a)
    local _, e3 = game.army.stop(leader_id)
    local ok1 = r1 == nil and e1 ~= nil and e1.code == "not_ready"
    local ok2 = e2 ~= nil and e2.code == "not_ready"
    local ok3 = e3 ~= nil and e3.code == "not_ready"
    return ok1 and ok2 and ok3,
      "route_to=" .. tostring(e1 and e1.code)
        .. ", move=" .. tostring(e2 and e2.code)
        .. ", stop=" .. tostring(e3 and e3.code)
  end)
  set_flag(game, "qa_ord_p1_done")
end

local function run_p2(game)
  ordered = {}
  check("ext_move_and_stop", function()
    local origin = var_int(game, "qa_ord_origin")
    local dest_a = var_int(game, "qa_ord_dest_a")
    if not leader_id or not follower_id then
      return false, "missing leader/follower from phase 1"
    end
    local _, fe = game.army.move(follower_id, dest_a)
    if not fe or fe.code ~= "rejected" then
      return false, "attached follower move was not rejected: " .. tostring(fe and fe.code)
    end
    local can_step, cse = game.army.can_step(leader_id, origin, dest_a)
    if cse ~= nil or can_step ~= true then
      return false, "can_step failed: " .. tostring(can_step) .. " / " .. tostring(cse and cse.message)
    end
    local route, re = game.army.route_to(leader_id, dest_a)
    if re ~= nil or not route or #route == 0 or route[#route] ~= dest_a then
      return false, "route_to failed: " .. tostring(re and re.message)
    end
    local _, me = game.army.move(leader_id, dest_a)
    if me ~= nil then
      return false, "leader move failed: " .. tostring(me.code) .. " " .. tostring(me.message)
    end
    local l1 = game.army.get(leader_id)
    local f1 = game.army.get(follower_id)
    if not route_ends_at(l1, dest_a) or l1.route_by ~= "this_mod" then
      return false, "after move leader route_by=" .. tostring(l1 and l1.route_by) .. " route_len=" .. tostring(l1 and #l1.route)
    end
    if not f1 or #f1.route == 0 then
      return false, "after move follower route was empty"
    end
    local _, se = game.army.stop(leader_id)
    if se ~= nil then
      return false, "leader stop failed: " .. tostring(se.code) .. " " .. tostring(se.message)
    end
    local l2 = game.army.get(leader_id)
    local f2 = game.army.get(follower_id)
    if not l2 or #l2.route ~= 0 or l2.route_by ~= nil then
      return false, "after stop leader route_by=" .. tostring(l2 and l2.route_by) .. " route_len=" .. tostring(l2 and #l2.route)
    end
    if not f2 or #f2.route ~= 0 then
      return false, "after stop follower route stayed non-empty"
    end
    local _, me2 = game.army.move(leader_id, dest_a)
    if me2 ~= nil then
      return false, "second leader move failed: " .. tostring(me2.code) .. " " .. tostring(me2.message)
    end
    return true
  end)
  set_flag(game, "qa_ord_p2_done")
end

local function run_p2_verify(game)
  check("own_guard_silent", function()
    local l = game.army.get(leader_id)
    if #ordered ~= 0 then
      return false, "expected 0 on_army_ordered signals for own move/stop, got " .. tostring(#ordered)
    end
    if not l or l.route_by ~= "this_mod" or #l.route == 0 then
      return false, "leader lost this_mod route_by after tick: " .. tostring(l and l.route_by)
    end
    return true
  end)
  set_flag(game, "qa_ord_p2_verified")
end

local function run_p3(game)
  check("peer_takeover", function()
    local dest_b = var_int(game, "qa_ord_dest_b")
    local l = game.army.get(leader_id)
    local f = game.army.get(follower_id)
    if #ordered ~= 0 then
      return false, "peer extension takeover unexpectedly raised on_army_ordered (" .. tostring(#ordered) .. ")"
    end
    if not route_ends_at(l, dest_b) or l.route_by ~= "other_mod" then
      return false, "expected route_by=other_mod to " .. tostring(dest_b) .. ", got " .. tostring(l and l.route_by)
    end
    if not f or #f.route == 0 then
      return false, "follower lost route after peer takeover"
    end
    return true
  end)
  set_flag(game, "qa_ord_p3_done")
end

local function run_p4(game)
  check("player_override", function()
    local dest_a = var_int(game, "qa_ord_dest_a")
    local l = game.army.get(leader_id)
    if not ordered_contains(leader_id) then
      return false, "player override did not deliver on_army_ordered for leader (count=" .. tostring(#ordered) .. ")"
    end
    if not route_ends_at(l, dest_a) or l.route_by ~= "player_or_game" then
      return false, "expected route_by=player_or_game to " .. tostring(dest_a) .. ", got " .. tostring(l and l.route_by)
    end
    return true
  end)
  set_flag(game, "qa_ord_p4_done")
end

return {
  on_session = function(game)
    tag = game.session.get().player
    leader_id = nil
    follower_id = nil
    done = {}
    ordered = {}
  end,
  on_army_ordered = function(_, army)
    ordered[#ordered + 1] = army
  end,
  on_frame = function(game)
    if not tag then
      return
    end
    if not done.p1 and has_flag(game, "qa_ord_p1_go") then
      done.p1 = true
      run_p1(game)
    elseif not done.p2 and has_flag(game, "qa_ord_p2_go") then
      done.p2 = true
      run_p2(game)
    elseif not done.p2v and has_flag(game, "qa_ord_p2_verify") then
      done.p2v = true
      run_p2_verify(game)
    elseif not done.p3 and has_flag(game, "qa_ord_p3_go") then
      done.p3 = true
      run_p3(game)
    elseif not done.p4 and has_flag(game, "qa_ord_p4_go") then
      done.p4 = true
      run_p4(game)
    end
  end,
}
