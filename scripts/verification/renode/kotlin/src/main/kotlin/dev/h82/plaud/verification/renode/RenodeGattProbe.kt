package dev.h82.plaud.verification.renode

import dev.h82.plaud.testing.TestLink
import kotlin.system.exitProcess

private const val RESPONSE_TIMEOUT_MS = 5_000u

private class ProbeFailure(message: String) : Exception(message)

private fun fail(message: String): Nothing = throw ProbeFailure(message)

private fun runProbe() {
    val input = System.`in`.bufferedReader(Charsets.UTF_8)
    val url = input.readLine() ?: fail("Expected a bridge URL and token on two stdin lines.")
    val token = input.readLine() ?: fail("Expected a bridge URL and token on two stdin lines.")

    val challenge = input.readLine()?.toUShortOrNull()?.toInt() ?: fail("Missing challenge.")
    val link = try {
        TestLink.remote(url, token)
    } catch (error: Exception) {
        fail("Could not connect to the bridge.")
    }

    link.use { opened ->
        try {
            val bytes = listOf(challenge shr 8, challenge and 255)
            for ((index, byte) in bytes.withIndex()) {
                if (!opened.write(byteArrayOf(byte.toByte()))) fail("Could not write to the guest.")
                val expected = byteArrayOf((index + 1).toByte(), (byte xor 0xa5).toByte())
                if (opened.receive(RESPONSE_TIMEOUT_MS)?.contentEquals(expected) != true) {
                    fail("The guest response did not match.")
                }
            }
        } finally {
            opened.disconnect()
        }
    }
}

fun main() {
    try {
        runProbe()
    } catch (failure: ProbeFailure) {
        System.err.println(failure.message)
        exitProcess(1)
    } catch (failure: Throwable) {
        System.err.println("Unexpected failure: ${failure.javaClass.simpleName}.")
        exitProcess(1)
    }
}
