# Bluetooth link

Wake the bound recorder and release other clients. Use the native example to scan, select the approved Note Pro, and establish a session. Disconnect and reconnect three times to check repeated connection and teardown behavior. Confirm that the device reports its status after each connection.

With an approved development trace, check project 881 or 883, protocol 20, service discovery at `1910`, subscription at `2bb0`, writes at `2bb1`, and normal authentication and clock sync. Verify unsubscribe or link teardown if directly visible. A notify characteristic without read capability makes the direct read check inapplicable. Repeated connections leave heap usage unverified.
