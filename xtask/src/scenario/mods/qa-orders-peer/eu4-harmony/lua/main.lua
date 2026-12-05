-- QA orders peer, a second test mod of the extension-actions scenario.
-- Verifies multi-extension route_by handoff ("other_mod" -> "this_mod") without
-- raising spurious player on_army_ordered signals.

local tag = nil
local done = false
local ordered = 0

local function scope()
  return { country = tag }
end

local function has_flag(game, name)
  local state = game.script.flag(scope(), name)
  return state ~= nil and state.set == true
end

local function var_int(game, name)
  local state = game.script.variable(scope(), name)
  if not state or not state.set then
    return nil
  end
  return math.floor(state.value + 0.5)
end

local function check(name, fn)
  local ok, passed, why = pcall(fn)
  if ok and passed then
    log("qa-orders-peer ok " .. name)
  else
    log("qa-orders-peer FAIL " .. name .. ": " .. tostring(ok and why or passed))
  end
end

return {
  on_session = function(game)
    tag = game.session.get().player
    done = false
    ordered = 0
  end,
  on_army_ordered = function()
    ordered = ordered + 1
  end,
  on_frame = function(game)
    if not tag or done or not has_flag(game, "qa_ord_peer_go") then
      return
    end
    done = true
    check("takeover", function()
      local origin = var_int(game, "qa_ord_origin")
      local dest_b = var_int(game, "qa_ord_dest_b")
      local leader = nil
      for _, a in ipairs(game.army.list()) do
        if a.kind == "army" and a.province == origin and #a.blocked == 0 then
          leader = a
          break
        end
      end
      if not leader then
        return false, "no unblocked land army at " .. tostring(origin)
      end
      if leader.route_by ~= "other_mod" then
        return false, "expected leader route_by=other_mod before takeover, got " .. tostring(leader.route_by)
      end
      if ordered ~= 0 then
        return false, "expected 0 on_army_ordered before takeover, got " .. tostring(ordered)
      end
      local _, err = game.army.move(leader.id, dest_b)
      if err ~= nil then
        return false, "peer move failed: " .. tostring(err.code) .. " " .. tostring(err.message)
      end
      local after = game.army.get(leader.id)
      if not after or after.route_by ~= "this_mod" or #after.route == 0 or after.route[#after.route] ~= dest_b then
        return false, "after peer move route_by=" .. tostring(after and after.route_by)
      end
      return true
    end)
    game.script.set_flag(scope(), "qa_ord_peer_done")
  end,
}
