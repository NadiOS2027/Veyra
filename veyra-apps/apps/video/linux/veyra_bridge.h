#ifndef VEYRA_BRIDGE_H_
#define VEYRA_BRIDGE_H_

#include <flutter_linux/flutter_linux.h>
#include <gtk/gtk.h>

void veyra_bridge_attach(FlView* view, GtkWindow* window);

#endif  // VEYRA_BRIDGE_H_
