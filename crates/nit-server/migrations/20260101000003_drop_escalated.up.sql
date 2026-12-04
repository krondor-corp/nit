-- escalated was dropped (2026-12-04): a thread back with you is answered.
-- Folded into the initial migration at the next wipe, with its comments
-- on `stops_held` and `threads.state` updated.
UPDATE threads SET state = 'answered' WHERE state = 'escalated';
UPDATE thread_events SET to_state = 'answered' WHERE to_state = 'escalated';
UPDATE thread_events SET from_state = 'answered' WHERE from_state = 'escalated';
