-- Each write a client may send again keeps its first result under the client's key, so a
-- retried request makes no second overlay (ADR 0044).

SELECT kernel.install_idempotency();
