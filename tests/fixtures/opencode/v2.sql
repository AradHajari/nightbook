CREATE TABLE session_v2 (id TEXT, parent_id TEXT, fork_session_id TEXT, directory TEXT, title TEXT, time_created INTEGER);
CREATE TABLE session_message (id TEXT, session_id TEXT, type TEXT, seq INTEGER, time_created INTEGER, time_updated INTEGER, data TEXT);
CREATE TABLE session_part (message_id TEXT, session_id TEXT, ordinal INTEGER, type TEXT, data TEXT);
INSERT INTO session_v2 VALUES ('s1', NULL, NULL, '/work/app', 'Slugs', 100), ('s2', NULL, 's1', '/work/app', 'Slugs (fork #1)', 200), ('s3', NULL, 's2', '/work/app', 'Slugs (fork #2)', 300), ('s4', 's1', NULL, '/work/app', NULL, 110);
INSERT INTO session_message VALUES
  ('msg_a', 's1', 'user', 1, 101, 101, '{"text": "Fix the slug", "files": []}'),
  ('msg_b', 's1', 'assistant', 2, 102, 103, '{"time": {"created": 1, "completed": 2}, "content": [{"type": "reasoning", "text": "secret"}, {"type": "text", "text": "Fixed."}, {"type": "tool", "id": "c", "name": "edit", "state": {"content": [{"type": "text", "text": "tool output"}]}}]}'),
  ('msg_c', 's1', 'synthetic', 3, 104, 104, '{"text": "injected"}'),
  ('msg_d', 's1', 'system', 4, 105, 105, '{"text": "injected"}'),
  ('msg_e', 's1', 'assistant', 5, 106, 107, '{"time": {"created": 1, "completed": 2}}'),
  ('msg_f', 's1', 'assistant', 6, 108, 108, '{"time": {"created": 108}, "content": [{"type": "text", "text": "Half an ans"}]}'),
  ('msg_x_1', 's2', 'user', 1, 101, 101, '{"text": "Fix the slug", "files": []}'),
  ('msg_g', 's2', 'user', 7, 201, 201, '{"text": "Only in the fork", "files": []}'),
  ('msg_y_1', 's3', 'user', 1, 101, 101, '{"text": "Fix the slug", "files": []}'),
  ('msg_z_7', 's3', 'user', 7, 201, 201, '{"text": "Only in the fork", "files": []}'),
  ('msg_h', 's4', 'user', 1, 111, 111, '{"text": "Work for my parent", "files": []}');
INSERT INTO session_part VALUES ('msg_e', 's1', 1, 'text', '{"type": "text", "text": "part two"}'), ('msg_e', 's1', 0, 'text', '{"type": "text", "text": "Part one,"}'), ('msg_e', 's1', 2, 'reasoning', '{"type": "reasoning", "text": "secret"}');
