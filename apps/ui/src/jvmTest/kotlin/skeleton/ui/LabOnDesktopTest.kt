package skeleton.ui

import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.seconds
import skeleton.core.Appearance
import skeleton.core.Attempt
import skeleton.core.Distance
import skeleton.core.Lab
import skeleton.core.LabEffect
import skeleton.core.LabEvent
import skeleton.core.Radio
import skeleton.core.Ranger
import skeleton.core.Ranging
import skeleton.core.ReaderId
import skeleton.core.Screen
import skeleton.core.SessionId
import skeleton.core.ShortAddress
import skeleton.core.SignalStrength
import skeleton.core.Trigger

/** A platform that only notes what it is asked. */
internal class NotedPlatform(private val bluetooth: Radio = Radio.ON) : LabPlatform {
    val asked = mutableListOf<LabEffect>()
    override var report: (LabEvent) -> Unit = {}

    override fun bluetooth(): Radio = bluetooth

    override fun uwb(): Radio = Radio.ON

    override fun nfc(): Radio = Radio.UNSUPPORTED

    override fun askForRadios() = Unit

    override fun perform(effect: LabEffect) {
        asked += effect
    }

    override fun close() = Unit
}

private val READER = ReaderId("AA:BB")

/** A tag, sixteen bytes that the lab skips, and the address. */
private val ACCESSORY = byteArrayOf(1) + ByteArray(16) + byteArrayOf(0x4C, 0x42)

private const val INITIALIZE_ANDROID = 0xA5.toByte()
private const val CONFIGURE_AND_START: Byte = 0x0B

class LabOnDesktopTest {
    @Test
    fun scanningCanBeSwitchedOnlyOnceBluetoothIsAllowed() {
        val switchable =
            Radio.entries.filter { bluetooth ->
                Stage(Device.PHONE, Screen.LAB, Appearance.LIGHT, bluetooth).use {
                    it.canSwitch("Scan for readers")
                }
            }
        assertEquals(listOf(Radio.UNSUPPORTED, Radio.OFF, Radio.ON), switchable)
    }

    @Test
    fun aFailedConnectionIsTriedAgain() {
        val platform = NotedPlatform()
        val lab = Lab()
        val model = LabModel(lab, platform)

        model.refreshRadios()
        model.send(LabEvent.ScanSwitched(true))
        model.send(LabEvent.ReaderSeen(READER, "Door", null, SignalStrength(-60)))
        model.send(LabEvent.AuthenticateTapped(READER))
        model.send(LabEvent.ConnectFailed(READER, "no answer"))

        val asked = platform.asked.filterIsInstance<LabEffect.Connect>()
        assertEquals(List(2) { LabEffect.Connect(READER, 10.seconds) }, asked)
        assertEquals(Attempt(number = 2u, limit = 3u), model.view.readers.single().attempt)

        lab.close()
    }

    @Test
    fun aNewScreenStartsAfreshAndTheOldOneClosingChangesNothing() {
        val lab = Lab()
        val old = LabModel(lab, NotedPlatform())
        old.refreshRadios()
        old.send(LabEvent.ScanSwitched(true))
        old.send(LabEvent.ReaderSeen(READER, "Door", null, SignalStrength(-60)))
        old.send(LabEvent.AuthenticateTapped(READER))

        val platform = NotedPlatform()
        val new = LabModel(lab, platform)
        assertEquals(false, new.view.scanning)
        assertEquals(emptyList(), new.view.readers)
        assertEquals(emptyList(), platform.asked)

        new.refreshRadios()
        new.send(LabEvent.ScanSwitched(true))
        assertTrue(LabEffect.StartScan in platform.asked)

        old.close()
        assertEquals(new.view, lab.view())
        assertTrue(lab.view().scanning)

        lab.close()
    }

    @Test
    fun anOldScreenStillTickingDoesNotHurryReadersOffTheList() {
        val lab = Lab()
        val old = LabModel(lab, NotedPlatform())
        val gap = 50.milliseconds
        Thread.sleep(gap.inWholeMilliseconds)
        val new = LabModel(lab, NotedPlatform())
        new.refreshRadios()
        new.send(LabEvent.ScanSwitched(true))
        new.send(LabEvent.ReaderSeen(READER, "Door", null, SignalStrength(-60)))

        // With a clock each, every round would count the gap between them again.
        val rounds = (20.seconds / gap).toInt()
        repeat(rounds) {
            old.tick()
            new.tick()
        }
        assertEquals(READER, lab.view().readers.singleOrNull()?.reader)

        lab.close()
    }

    @Test
    fun aReaderWithTheRadioShowsItsDistance() {
        val platform = NotedPlatform()
        val lab = Lab()
        val model = LabModel(lab, platform)

        model.refreshRadios()
        model.send(LabEvent.ScanSwitched(true))
        model.send(LabEvent.TriggerChosen(Trigger.HELD))
        model.send(LabEvent.ReaderSeen(READER, "Door", null, SignalStrength(-60)))
        model.send(LabEvent.ReaderConnected(READER))
        model.send(LabEvent.RangingAvailable(READER))
        assertTrue(LabEffect.PrepareRanging(READER) in platform.asked)

        val phone = Ranger.Fira(ShortAddress(byteArrayOf(0x12, 0x34)), SessionId(7u))
        model.send(LabEvent.RangingPrepared(READER, phone))
        val hello = platform.asked.filterIsInstance<LabEffect.WriteRanging>().single()
        assertContentEquals(byteArrayOf(INITIALIZE_ANDROID), hello.bytes)

        model.send(LabEvent.RangingReceived(READER, ACCESSORY))
        val started = platform.asked.filterIsInstance<LabEffect.StartFiraRanging>().single()
        assertEquals(SessionId(7u), started.session.id)
        assertContentEquals(byteArrayOf(0x4C, 0x42), started.session.peer.bytes)
        val config = platform.asked.filterIsInstance<LabEffect.WriteRanging>().last()
        assertEquals(CONFIGURE_AND_START, config.bytes.first())
        // The session's identifier, high byte first, and the phone's address.
        assertContentEquals(byteArrayOf(0, 0, 0, 7), config.bytes.sliceArray(5..8))
        assertContentEquals(byteArrayOf(0x12, 0x34), config.bytes.takeLast(2).toByteArray())
        assertEquals(Ranging.STARTING, model.view.readers.single().ranging)

        model.send(LabEvent.Ranged(READER, Distance(142u)))
        val shown = model.view.readers.single()
        assertEquals(Ranging.MEASURING, shown.ranging)
        assertEquals("1.42 m", shown.ranging.words(shown.distance))

        lab.close()
    }
}
