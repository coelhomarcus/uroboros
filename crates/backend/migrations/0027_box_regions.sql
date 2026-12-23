-- A box no longer borrows the spine of one sold on the other side of the world, and fan ports are left
-- out. What was kept of the file of LaunchBox has both, so it is thrown away, and the next sync reads
-- the file again.
DELETE FROM launchbox_games;
DELETE FROM launchbox_titles;
DELETE FROM launchbox_reads;
