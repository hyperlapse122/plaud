package dev.h82.plaud.testing

import dev.h82.plaud.Gatt

/** Adapts the companion test link to the production SDK's transport interface. */
class TestGatt(private val link: TestLink) : Gatt {
    override fun write(data: ByteArray): Boolean = link.write(data)
    override fun receive(timeoutMs: UInt): ByteArray? = link.receive(timeoutMs)
    override fun elapsedMs(): ULong = link.elapsedMs()
    override fun disconnect() = link.disconnect()
}
