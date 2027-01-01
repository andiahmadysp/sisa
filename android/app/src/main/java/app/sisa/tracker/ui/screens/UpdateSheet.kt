package app.sisa.tracker.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.sisa.tracker.UpdateOffer
import app.sisa.tracker.ui.components.SisaSheet
import app.sisa.tracker.ui.theme.BricolageGrotesque
import app.sisa.tracker.ui.theme.PlusJakartaSans
import app.sisa.tracker.ui.theme.SisaRadii
import app.sisa.tracker.ui.theme.SisaThemeTokens

/** Tells the user a newer version exists; Later keeps it quiet until an even newer one ships. */
@Composable
internal fun UpdateSheet(
    offer: UpdateOffer,
    installedVersion: String,
    onUpdate: () -> Unit,
    onLater: () -> Unit,
) {
    val colors = SisaThemeTokens.colors
    SisaSheet(onDismiss = onLater) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 20.dp, end = 20.dp, bottom = 28.dp),
        ) {
            Text(
                text = "Update available",
                fontFamily = BricolageGrotesque,
                fontWeight = FontWeight.Bold,
                fontSize = 20.sp,
                color = colors.ink,
            )
            Text(
                text = "Version ${offer.version} is ready. You have $installedVersion.",
                fontFamily = PlusJakartaSans,
                fontSize = 14.sp,
                color = colors.muted,
                modifier = Modifier.padding(top = 4.dp),
            )
            if (offer.notes.isNotBlank()) {
                Box(
                    modifier = Modifier
                        .padding(top = 16.dp)
                        .fillMaxWidth()
                        .heightIn(max = 220.dp)
                        .clip(RoundedCornerShape(SisaRadii.Chip))
                        .background(colors.paper)
                        .verticalScroll(rememberScrollState())
                        .padding(16.dp),
                ) {
                    Text(
                        text = offer.notes,
                        fontFamily = PlusJakartaSans,
                        fontSize = 14.sp,
                        color = colors.ink,
                    )
                }
            }
            Button(
                onClick = onUpdate,
                shape = RoundedCornerShape(SisaRadii.Button),
                colors = ButtonDefaults.buttonColors(
                    containerColor = colors.primary,
                    contentColor = colors.onPrimary,
                ),
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 24.dp)
                    .height(56.dp),
            ) {
                Text(
                    text = "Download update",
                    fontFamily = PlusJakartaSans,
                    fontWeight = FontWeight.Bold,
                    fontSize = 15.sp,
                )
            }
            QuietButton(
                label = "Later",
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 8.dp),
                onClick = onLater,
            )
        }
    }
}
