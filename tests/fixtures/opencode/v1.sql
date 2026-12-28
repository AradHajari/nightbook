CREATE TABLE session (id TEXT, parent_id TEXT, directory TEXT, title TEXT, time_created INTEGER);
CREATE TABLE message (id TEXT, session_id TEXT, time_created INTEGER, time_updated INTEGER, data TEXT);
CREATE TABLE part (id TEXT, message_id TEXT, session_id TEXT, data TEXT);
INSERT INTO session VALUES ('s1', NULL, '/work/app', 'Slugs', 100), ('s2', 's1', '/work/app', 'Sub', 100);
INSERT INTO message VALUES
  ('m1', 's1', 101, 101, '{"role": "user"}'),
  ('m2', 's1', 102, 102, '{"role": "assistant", "time": {"created": 1, "completed": 2}}'),
  ('m3', 's1', 103, 103, '{"role": "assistant", "time": {"created": 1}}'),
  ('m4', 's2', 104, 104, '{"role": "user"}');
INSERT INTO part VALUES
  ('p1', 'm1', 's1', '{"type": "text", "text": "Fix the slug"}'),
  ('p2', 'm1', 's1', '{"type": "text", "text": "injected", "synthetic": true}'),
  ('p3', 'm1', 's1', '{"type": "text", "text": "ignored", "ignored": true}'),
  ('p4', 'm2', 's1', '{"type": "reasoning", "text": "secret"}'),
  ('p5', 'm2', 's1', '{"type": "text", "text": "Fixed."}'),
  ('p6', 'm2', 's1', '{"type": "tool", "tool": "edit", "state": {"output": "tool output"}}'),
  ('p7', 'm3', 's1', '{"type": "text", "text": "Half an ans"}'),
  ('p8', 'm4', 's1', '{"type": "text", "text": "Work for my parent"}');
