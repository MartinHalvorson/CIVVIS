-- Shared by the Quick Deals UI, its gameplay enactor, and the receiving CIVVIS
-- seat. Bind a quote to the exact engine items, not just a leader, price or
-- 31-bit board id.
CivvisQuickDealsTerms = {};

function CivvisQuickDealsTerms.key(deal)
	local rows = {};
	for item in deal:Items() do
		local kind = item:GetType();
		local value, subtype = "", "";
		if kind == DealItemTypes.RESOURCES or kind == DealItemTypes.GREATWORK then
			value = item:GetValueType();
		end
		if kind == DealItemTypes.AGREEMENTS or kind == DealItemTypes.GREATWORK then
			subtype = item:GetSubType();
		end
		rows[#rows + 1] = table.concat({ item:GetFromPlayerID(), kind,
			item:GetAmount(), item:GetDuration(), value, subtype }, ":");
	end
	table.sort(rows);
	return #rows > 0 and table.concat(rows, ";") or nil;
end

-- Pure Favor trades use the same one-Gold-per-point hard floor as the
-- native CIVVIS sale planner. Count actual installments, not just lump Gold.
-- Mixed/barter quotes remain on the ordinary negotiator.
function CivvisQuickDealsTerms.favorPrice(deal, pid, other)
	if not DealItemTypes.FAVOR then return true; end
	local owner, payer, favor, gold = nil, nil, 0, 0;
	for item in deal:Items() do
		local kind, from = item:GetType(), item:GetFromPlayerID();
		if kind == DealItemTypes.FAVOR and (owner == nil or owner == from) then
			owner, favor = from, favor + item:GetAmount();
		elseif kind == DealItemTypes.GOLD and (payer == nil or payer == from) then
			payer = from;
			gold = gold + item:GetAmount() * math.max(1, item:GetDuration());
		else
			return true;
		end
	end
	if favor <= 0 then return true; end
	local opposite = owner == pid and other or pid;
	return gold >= favor and payer == opposite;
end

function CivvisQuickDealsTerms.reviewed(run, proposer, seat, turn, deal)
	local reviews = ExposedMembers.CivvisQuickDealsReviews;
	local review = type(reviews) == "table" and reviews[tostring(proposer) .. ":" .. tostring(seat)] or nil;
	return review ~= nil and review.run == run and turn >= review.turn and turn <= review.turn + 1
		and review.key ~= nil and review.key == CivvisQuickDealsTerms.key(deal);
end
