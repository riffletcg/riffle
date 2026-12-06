-- The models area keeps nothing of anyone's: it counts each person's requests, since each
-- one costs money, and a limit on a free feature is not a paywall.
SELECT kernel.install_rate_counters();
