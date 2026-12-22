-- The default is playable through Play Now. No configuration screen is required.
INSERT INTO Parameters
  (ParameterId, Name, Description, Domain, DefaultValue, ConfigurationGroup,
   ConfigurationId, GroupId, SortIndex, SupportsLANMultiplayer, SupportsInternetMultiplayer,
   SupportsPlayByCloud)
VALUES
  ('CivvisLineup', 'CIVVIS AI fix', 'Give each computer opponent a specialty or practice against one playbook. Opponents switch if their victory becomes impossible.',
   'CivvisLineups', 'mixed', 'Game', 'CIVVIS_LINEUP', 'GameOptions', 215, 0, 0, 0),
  ('CivvisOpenBook', 'CIVVIS open playbooks', 'See how rivals you have met change plans in Reports. Leave off to keep their decisions secret.',
   'bool', 0, 'Game', 'CIVVIS_OPEN_BOOK', 'GameOptions', 216, 0, 0, 0);

INSERT INTO DomainValues (Domain, Value, Name, Description, SortIndex) VALUES
  ('CivvisLineups', 'mixed',    'Mixed rivals', 'Deal different specialties from the enabled victories, starting with top CIVVIS performers.', 10),
  ('CivvisLineups', 'strong',   'Strongest', 'Every opponent takes the path the game''s AI wins with most: science, and culture for one in five.', 15),
  ('CivvisLineups', 'jack',     'JackOfAllTrades', 'Every rival weighs its position and chooses its own path.', 20),
  ('CivvisLineups', 'holy',     'HolyRoller', 'Race for a Great Prophet, then spread a religion.', 30),
  ('CivvisLineups', 'tourist',  'TouristTrap', 'Build a cultural core and turn Great Works into tourism.', 40),
  ('CivvisLineups', 'moonshot', 'MoonshotMaven', 'Develop Campuses and industry to win the space race.', 50),
  ('CivvisLineups', 'swing',    'SwingVote', 'Earn envoys, accumulate Favor and pursue diplomatic wonders.', 60),
  ('CivvisLineups', 'siege',    'SiegeTheDay', 'Prepare a combined army and threaten original capitals.', 70);
