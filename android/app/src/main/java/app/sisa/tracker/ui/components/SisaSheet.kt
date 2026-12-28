package app.sisa.tracker.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import app.sisa.tracker.ui.theme.SisaRadii
import app.sisa.tracker.ui.theme.SisaThemeTokens

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SisaSheet(onDismiss: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    val colors = SisaThemeTokens.colors
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = colors.card,
        shape = RoundedCornerShape(topStart = SisaRadii.Sheet, topEnd = SisaRadii.Sheet),
        dragHandle = {
            Box(
                modifier = Modifier
                    .padding(top = 12.dp, bottom = 8.dp)
                    .size(width = 40.dp, height = 5.dp)
                    .clip(RoundedCornerShape(3.dp))
                    .background(colors.line),
            )
        },
        content = content,
    )
}
