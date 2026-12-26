-- PillowRandomPicture: gives the pillows the picture sets of the mod in turn, on a back and on the ground.
-- Installed and removed by PD3 Skin Studio. Your own edits are lost when you apply again.
-- A pillow on a back can also show front and back in turn: some slots hold the pictures with front and back exchanged.
-- The pictures are extra material slots of the pillow model. Only the look of the bag changes.

local DELAY_MS, TRIES = 30, 20       -- wait until the bag has its model and its number
local CHECKS = { 300, 1500 }         -- the game may set its own material later
local LOG_MAX = 80
local logged = 0

local function log(text)
    if logged < LOG_MAX then
        logged = logged + 1
        print("[PillowRandomPicture] " .. text .. "\n")
    end
end
local function try(fn)
    local ok, value = pcall(fn)
    return ok and value or nil
end
local function name(object)
    return try(function() return object:IsValid() and object:GetFName():ToString() end) or "none"
end

-- Depending on the UE4SS version a list is a plain table or an array with ForEach, and items may be wrapped.
local function each(list, fn)
    local function visit(item)
        local inner = try(function() return item:get() end)
        fn(name(inner) ~= "none" and inner or item)
    end
    if type(list) == "table" then
        for _, item in pairs(list) do visit(item) end
    elseif list then
        list:ForEach(function(_, item) visit(item) end)
    end
end

local function pillow(bag)
    local found
    each(bag:K2_GetComponentsByClass(StaticFindObject("/Script/Engine.MeshComponent")), function(mesh)
        local model = name(try(function() return mesh:GetSkeletalMeshAsset() end))
        if not found and model:find("MoneyBag", 1, true) then found = mesh end
    end)
    return found
end

-- The game numbers its bags. A bag keeps the number when it is picked up or thrown, and so its picture.
-- New bags get the sets in order: 1, 2, 3 and so on, then 1 again.
local picks, bags, carried = {}, 0, 0
local function number(bag, field)
    return try(function()
        local handle = bag[field]
        return handle.BagType:IsValid() and handle.Id or nil
    end)
end
local function choose(id, count)
    local pick = type(id) == "number" and picks[id]
    if not pick or pick > count then
        pick = bags % (count + 1)
        bags = bags + 1
        if type(id) == "number" then picks[id] = pick end
    end
    return pick
end

-- The extra slots hold M_BodyPillowB, M_BodyPillowC and so on. With exchanged sides: M_BodyPillowTurnedA (the
-- first picture), M_BodyPillowTurnedB and so on.
local function pictures(mesh)
    local list, turned = {}, {}
    for slot = 1, mesh:GetNumMaterials() - 1 do
        local material = mesh:GetMaterial(slot)
        local text = name(material)
        if text:find("BodyPillowTurned", 1, true) then turned[#turned + 1] = material
        elseif text:find("BodyPillow", 1, true) then list[#list + 1] = material end
    end
    return list, turned
end

-- The game puts its own material on some bags, such as meth. Then the first picture must be set too.
local FIRST = "/BodyPillowLoot/Materials/M_BodyPillow.M_BodyPillow"
local function ours(text) return text:find("BodyPillow", 1, true) or text:find("MI_MoneyBag_PD3", 1, true) end
local function first(mesh)
    local found = try(function() return StaticFindObject(FIRST) end)
    if name(found) == "M_BodyPillow" then return found end
    return try(function() return mesh:GetSkeletalMeshAsset().Materials[1].MaterialInterface end)
end

local function handle(bag, field, left)
    ExecuteInGameThreadWithDelay(DELAY_MS, function()
        local ok, result = pcall(function()
            if not bag:IsValid() or name(bag):find("Default__", 1, true) then return "skip" end
            local mesh = pillow(bag)
            if not mesh then return "wait" end
            local id = number(bag, field)
            if id == nil and left > 1 then return "wait" end
            local list, turned = pictures(mesh)
            local before = name(mesh:GetMaterial(0))
            if #list + #turned == 0 then
                log("no extra pictures, slots=" .. tostring(mesh:GetNumMaterials()) .. " first=" .. before)
                return "done"
            end
            local pick = choose(id, #list) -- 0 is the first picture
            local other = false
            if turned[pick + 1] then -- only on a back: front, back, front and so on
                carried = carried + 1
                other = carried % 2 == 0
            end
            log(string.format("picture %d of %d%s on %s, number %s, was %s", pick + 1, #list + 1,
                other and " turned" or "", name(bag), tostring(id), before))
            local wanted = other and turned[pick + 1] or list[pick]
            if not wanted then
                if ours(before) then return "done" end
                log("  its material: " .. tostring(try(function() return mesh:GetMaterial(0):GetFullName() end)))
                wanted = first(mesh)
                if not ours(name(wanted)) then log("  first picture not found") return "done" end
            end
            mesh:SetMaterial(0, wanted)
            log("  now " .. name(mesh:GetMaterial(0)))
            for _, ms in ipairs(CHECKS) do
                ExecuteInGameThreadWithDelay(ms, function()
                    pcall(function()
                        if not (bag:IsValid() and mesh:IsValid() and wanted:IsValid()) then return end
                        local now = name(mesh:GetMaterial(0))
                        if now ~= "none" and now ~= name(wanted) then
                            log("  after " .. ms .. " ms it was " .. now .. ", set again")
                            mesh:SetMaterial(0, wanted)
                        end
                    end)
                end)
            end
            return "done"
        end)
        if not ok then
            log("error: " .. tostring(result))
        elseif result == "wait" then
            if left > 1 then handle(bag, field, left - 1) else log("no pillow on " .. name(bag)) end
        end
    end)
end

NotifyOnNewObject("/Script/Starbreeze.SBZBagItem", function(bag) handle(bag, "Bag", TRIES) end)
NotifyOnNewObject("/Script/Starbreeze.SBZCarriedBag", function(bag) handle(bag, "BagHandle", TRIES) end)
-- Numbers can start again in the next heist, so the order does too.
pcall(function() RegisterInitGameStatePostHook(function() picks, bags, carried = {}, 0, 0 end) end)
print("[PillowRandomPicture] loaded\n")
