package flux.tv

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

@Composable
fun Accounts(account: Account, close: () -> Unit) {
    val session = LocalApp.current.session
    val viewers = remember { session.accounts() }
    var adding by remember { mutableStateOf(false) }
    val back = { if (adding) adding = false else close() }
    BackHandler(onBack = back)
    if (adding) {
        val guest = remember { session.guest() }
        CompositionLocalProvider(LocalScreen provides "pair") {
            CodeScreen(guest, { account.switch(guest) }, back, adding = true)
        }
        return
    }
    Column(Modifier.fillMaxSize(), Arrangement.spacedBy(30.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
        Label("Who’s watching?", style = Type.Hero)
        LazyRow(Modifier.fillMaxWidth(), contentPadding = PaddingValues(horizontal = Edge, vertical = 10.dp),
            horizontalArrangement = Arrangement.spacedBy(24.dp, Alignment.CenterHorizontally)) {
            items(viewers, key = { it.remembered!!.id }) { viewer ->
                val user = viewer.remembered!!
                val current = account.user.id == user.id
                Person(user.name.take(1).uppercase(), user.name, if (current) "Watching now" else "", Modifier.focusKey("viewer/${user.id}", first = viewer == viewers.first())) {
                    if (current) close() else account.switch(viewer)
                }
            }
            item("add") {
                Person("+", "Add account", "Pair with code", Modifier.focusKey("add", first = viewers.isEmpty())) { adding = true }
            }
        }
        Action("Back to settings", close)
    }
}

@Composable
private fun Person(initial: String, name: String, note: String, modifier: Modifier, choose: () -> Unit) {
    Pressable(choose, modifier.width(154.dp)) { focused ->
        Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
            Box(Modifier.size(90.dp).background(if (focused) Tokens.Accent else Tokens.Raised, CircleShape), contentAlignment = Alignment.Center) {
                Label(initial, style = Type.Hero, color = if (focused) Tokens.Bg else Tokens.Text)
            }
            Label(name, style = Type.Title, lines = 1)
            Label(note, style = Type.Small, color = Tokens.Muted, lines = 1)
        }
    }
}
