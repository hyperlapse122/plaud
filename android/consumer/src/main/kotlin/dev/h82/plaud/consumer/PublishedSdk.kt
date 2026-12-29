package dev.h82.plaud.consumer

import android.content.Context
import dev.h82.plaud.AndroidBle
import dev.h82.plaud.PlaudClient

object PublishedSdk {
    fun bluetooth(context: Context): AndroidBle = AndroidBle(context)
    fun client(context: Context): PlaudClient = PlaudClient(context.filesDir.resolve("recordings").absolutePath)
}
