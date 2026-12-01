-- Shared by the Quick Deals UI and the receiving CIVVIS seat. Bind a reviewed
-- quote to the exact engine items, not just a leader, price or 31-bit board id.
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

function CivvisQuickDealsTerms.reviewed(run, proposer, seat, turn, deal)
	local reviews = ExposedMembers.CivvisQuickDealsReviews;
	local review = type(reviews) == "table" and reviews[tostring(proposer) .. ":" .. tostring(seat)] or nil;
	return review ~= nil and review.run == run and turn >= review.turn and turn <= review.turn + 1
		and review.key ~= nil and review.key == CivvisQuickDealsTerms.key(deal);
end
