package skeleton.ui

import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import skeleton.core.Lab
import skeleton.core.LabEffect
import skeleton.core.LabEvent
import skeleton.core.Radio
import skeleton.core.Ranger
import skeleton.core.Ranging
import skeleton.core.Trigger

/** A platform whose radios are whatever the test says, and which only notes what it is asked. */
private class NotedPlatform : LabPlatform {
    val asked = mutableListOf<LabEffect>()
    override var report: (LabEvent) -> Unit = {}

    override fun bluetooth(): Radio = Radio.ON

    override fun uwb(): Radio = Radio.ON

    override fun nfc(): Radio = Radio.UNSUPPORTED

    override fun askForRadios() = Unit

    override fun perform(effect: LabEffect) {
        asked += effect
    }

    override fun close() = Unit
}

private const val READER = "AA:BB"

/** A session offer as a reader sends it: a tag, the identifier, channel, preamble, address, key. */
private val OFFER =
    byteArrayOf(2, 7, 0, 0, 0, 9, 9, 0x4C, 0x42, 1, 2, 3, 4, 5, 6, 7, 8)

/**
 * The lab's model with a platform a test controls, which is how a gallery would show the lab's
 * screen in each of its states.
 */
class LabOnDesktopTest {
    @Test
    fun aReaderWithTheRadioShowsItsDistance() {
        val platform = NotedPlatform()
        val lab = Lab()
        val model = LabModel(lab, platform)

        model.refreshRadios()
        model.send(LabEvent.ScanSwitched(true))
        model.send(LabEvent.TriggerChosen(Trigger.HELD))
        model.send(LabEvent.ReaderSeen(READER, "Door", (-60).toShort()))
        model.send(LabEvent.ReaderConnected(READER))
        model.send(LabEvent.RangingAvailable(READER))
        assertTrue(LabEffect.PrepareRanging(READER) in platform.asked)

        model.send(LabEvent.RangingPrepared(READER, Ranger.Fira(byteArrayOf(0x12, 0x34))))
        val hello = platform.asked.filterIsInstance<LabEffect.WriteRanging>().single()
        assertContentEquals(byteArrayOf(1, 0, 0x12, 0x34), hello.bytes)

        model.send(LabEvent.RangingReceived(READER, OFFER))
        val started = platform.asked.filterIsInstance<LabEffect.StartFiraRanging>().single()
        assertEquals(7u, started.session.id)
        assertContentEquals(byteArrayOf(0x4C, 0x42), started.session.peer)
        assertEquals(Ranging.STARTING, model.view.readers.single().ranging)

        model.send(LabEvent.Ranged(READER, 142u))
        val shown = model.view.readers.single()
        assertEquals(Ranging.MEASURING, shown.ranging)
        assertEquals(142u, shown.distance)

        lab.close()
    }
}
