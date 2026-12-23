import {
  CopyIcon,
  KeyRoundIcon,
  LayoutDashboardIcon,
  PencilIcon,
  SettingsIcon,
  Trash2Icon,
  UserCogIcon,
} from "lucide-react"
import { useEffect, useState } from "react"
import { useSearchParams } from "react-router"
import { toast } from "sonner"

import {
  DataView,
  MutedCell,
  PrimaryCell,
  type DataViewColumn,
} from "@/components/shared/data-view"
import { RowActionsMenu } from "@/components/shared/row-actions-menu"
import { Button } from "@/components/ui/button"
import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandSeparator,
  CommandShortcut,
} from "@/components/ui/command"
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@/components/ui/dialog"
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuShortcut,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu"
import {
  Popover,
  PopoverContent,
  PopoverDescription,
  PopoverHeader,
  PopoverTitle,
  PopoverTrigger,
} from "@/components/ui/popover"
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetFooter,
  SheetHeader,
  SheetTitle,
  SheetTrigger,
} from "@/components/ui/sheet"
import { Switch } from "@/components/ui/switch"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip"

import { GalleryRow, GallerySection } from "./gallery-section"

const keys = [
  { name: "openclaw", key: "b5cc", created: "Feb 18", expires: null, on: true },
  {
    name: "ci-deploy",
    key: "91af",
    created: "Mar 2",
    expires: "Jun 2",
    on: false,
  },
]

const keyColumns: DataViewColumn<(typeof keys)[number]>[] = [
  {
    id: "name",
    header: "Name",
    width: "minmax(12rem,2fr)",
    hideable: false,
    cell: (k) => (
      <PrimaryCell
        icon={KeyRoundIcon}
        title={k.name}
        subtitle={`Created ${k.created}`}
      />
    ),
  },
  {
    id: "key",
    header: "Key",
    width: "max-content",
    cell: (k) => <MutedCell mono>••••••{k.key}</MutedCell>,
  },
  {
    id: "expires",
    header: "Expires",
    width: "max-content",
    cell: (k) => <MutedCell>{k.expires ?? "Never"}</MutedCell>,
  },
  {
    id: "enabled",
    header: "Enabled",
    width: "max-content",
    cell: (k) => <Switch defaultChecked={k.on} aria-label="Enabled" />,
  },
]

function MenuItems() {
  const [showHidden, setShowHidden] = useState(true)
  const [sort, setSort] = useState("name")
  return (
    <>
      <DropdownMenuLabel>Key</DropdownMenuLabel>
      <DropdownMenuItem>
        <PencilIcon />
        Edit
        <DropdownMenuShortcut>⌘E</DropdownMenuShortcut>
      </DropdownMenuItem>
      <DropdownMenuItem>
        <CopyIcon />
        Duplicate
      </DropdownMenuItem>
      <DropdownMenuItem disabled>
        <SettingsIcon />
        Permissions
      </DropdownMenuItem>
      <DropdownMenuSeparator />
      <DropdownMenuCheckboxItem
        checked={showHidden}
        onCheckedChange={setShowHidden}
      >
        Show disabled keys
      </DropdownMenuCheckboxItem>
      <DropdownMenuRadioGroup value={sort} onValueChange={setSort}>
        <DropdownMenuRadioItem value="name">Sort by name</DropdownMenuRadioItem>
        <DropdownMenuRadioItem value="date">Sort by date</DropdownMenuRadioItem>
      </DropdownMenuRadioGroup>
      <DropdownMenuSeparator />
      <DropdownMenuItem variant="destructive">
        <Trash2Icon />
        Delete key
      </DropdownMenuItem>
    </>
  )
}

export function OverlaysSection() {
  const [params] = useSearchParams()
  const open = params.get("open")
  const [dialogOpen, setDialogOpen] = useState(open === "dialog")
  const [sheetOpen, setSheetOpen] = useState(open === "sheet")

  useEffect(() => {
    if (open !== "toast") return
    toast.success("API key created", {
      description: "Copy it now: it is shown only once.",
      duration: Infinity,
    })
    toast.error("Could not reach the server", { duration: Infinity })
    toast.warning("Disk is almost full", { duration: Infinity })
    toast.info("Backups run at 03:00", { duration: Infinity })
    toast("Deployment queued", {
      duration: Infinity,
      action: { label: "View log", onClick: () => {} },
    })
  }, [open])

  return (
    <GallerySection id="overlays" title="Tabs, table, menus and overlays">
      <div id="ds-tabs" className="stack scroll-mt-16 gap-6">
        <Tabs defaultValue="keys">
          <TabsList variant="underlined">
            <TabsTrigger value="keys">
              <KeyRoundIcon strokeWidth={1.5} />
              API keys
            </TabsTrigger>
            <TabsTrigger value="accounts">
              <UserCogIcon strokeWidth={1.5} />
              Service accounts
            </TabsTrigger>
            <TabsTrigger value="overview">
              <LayoutDashboardIcon strokeWidth={1.5} />
              Overview
            </TabsTrigger>
          </TabsList>
          <TabsContent value="keys" className="pt-2 text-secondary">
            Underlined page tabs (variant <code>underlined</code>, alias{" "}
            <code>line</code>).
          </TabsContent>
        </Tabs>
        <GalleryRow label="pill">
          <Tabs defaultValue="a">
            <TabsList variant="pill">
              <TabsTrigger value="a">Day</TabsTrigger>
              <TabsTrigger value="b">Week</TabsTrigger>
              <TabsTrigger value="c">Month</TabsTrigger>
            </TabsList>
          </Tabs>
        </GalleryRow>
        <GalleryRow label="muted-pill">
          <Tabs defaultValue="a">
            <TabsList variant="muted-pill">
              <TabsTrigger value="a">Day</TabsTrigger>
              <TabsTrigger value="b">Week</TabsTrigger>
              <TabsTrigger value="c">Month</TabsTrigger>
            </TabsList>
          </Tabs>
        </GalleryRow>
        <GalleryRow label="secondary-pill">
          <Tabs defaultValue="a">
            <TabsList variant="secondary-pill">
              <TabsTrigger value="a">Day</TabsTrigger>
              <TabsTrigger value="b">Week</TabsTrigger>
              <TabsTrigger value="c">Month</TabsTrigger>
            </TabsList>
          </Tabs>
        </GalleryRow>
      </div>

      <div id="ds-table" className="scroll-mt-16">
        <DataView
          id="ds-keys"
          rows={keys}
          getRowId={(k) => k.name}
          toolbar={false}
          pageSize={0}
          columns={keyColumns}
          rowActions={(k) => (
            <RowActionsMenu
              label={`Actions for ${k.name}`}
              actions={[
                { label: "Rename", icon: PencilIcon, onSelect: () => {} },
                {
                  label: "Delete",
                  icon: Trash2Icon,
                  destructive: true,
                  onSelect: () => {},
                },
              ]}
            />
          )}
          empty={{ icon: <KeyRoundIcon />, title: "No API keys yet" }}
        />
      </div>

      <div
        id="ds-menu"
        className="flex h-[22rem] scroll-mt-16 items-start gap-6"
      >
        <DropdownMenu modal={false} open={open === "menu" ? true : undefined}>
          <DropdownMenuTrigger asChild>
            <Button variant="outline" size="sm">
              Open menu
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent className="w-56">
            <MenuItems />
          </DropdownMenuContent>
        </DropdownMenu>
      </div>

      <GalleryRow label="dialog / sheet">
        <Dialog open={dialogOpen} onOpenChange={setDialogOpen}>
          <DialogTrigger asChild>
            <Button variant="outline" size="sm">
              Open dialog
            </Button>
          </DialogTrigger>
          <DialogContent className="sm:max-w-md">
            <DialogHeader>
              <DialogTitle>Create API key</DialogTitle>
              <DialogDescription>
                The key is shown once. Store it somewhere safe.
              </DialogDescription>
            </DialogHeader>
            <p className="text-sm text-secondary">
              Keys can be disabled or deleted at any time from this page.
            </p>
            <DialogFooter>
              <DialogClose asChild>
                <Button variant="outline">Cancel</Button>
              </DialogClose>
              <Button>Create key</Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
        <Sheet open={sheetOpen} onOpenChange={setSheetOpen}>
          <SheetTrigger asChild>
            <Button variant="outline" size="sm">
              Open sheet
            </Button>
          </SheetTrigger>
          <SheetContent className="sm:max-w-md">
            <SheetHeader>
              <SheetTitle>Key details</SheetTitle>
              <SheetDescription>openclaw · created Feb 18</SheetDescription>
            </SheetHeader>
            <div className="flex-1 px-5 text-sm text-secondary">
              Sheet body.
            </div>
            <SheetFooter>
              <Button variant="outline">Cancel</Button>
              <Button>Save</Button>
            </SheetFooter>
          </SheetContent>
        </Sheet>
      </GalleryRow>

      <GalleryRow label="tooltip / popover">
        <div
          id="ds-tooltip"
          className="flex h-24 w-64 scroll-mt-16 items-end pl-16"
        >
          <Tooltip open={open === "tooltip" ? true : undefined}>
            <TooltipTrigger asChild>
              <Button variant="outline" size="sm">
                Hover me
              </Button>
            </TooltipTrigger>
            <TooltipContent>Feb 18, 2026, 8:02 PM</TooltipContent>
          </Tooltip>
        </div>
        <Popover open={open === "popover" ? true : undefined}>
          <PopoverTrigger asChild>
            <Button variant="outline" size="sm">
              Open popover
            </Button>
          </PopoverTrigger>
          <PopoverContent>
            <PopoverHeader>
              <PopoverTitle>Usage this month</PopoverTitle>
              <PopoverDescription>
                12,400 of 100,000 requests
              </PopoverDescription>
            </PopoverHeader>
          </PopoverContent>
        </Popover>
      </GalleryRow>

      <GalleryRow label="toast">
        <Button
          variant="outline"
          size="sm"
          onClick={() => toast.success("API key created")}
        >
          Success
        </Button>
        <Button
          variant="outline"
          size="sm"
          onClick={() => toast.error("Could not reach the server")}
        >
          Error
        </Button>
        <Button
          variant="outline"
          size="sm"
          onClick={() => toast.info("Backups run at 03:00")}
        >
          Info
        </Button>
        <Button
          variant="outline"
          size="sm"
          onClick={() => toast.warning("Disk is almost full")}
        >
          Warning
        </Button>
        <Button
          variant="outline"
          size="sm"
          onClick={() =>
            toast.success("API key created", {
              description: "Copy it now: it is shown only once.",
            })
          }
        >
          With description
        </Button>
        <Button
          variant="outline"
          size="sm"
          onClick={() =>
            toast("Deployment queued", {
              action: { label: "View log", onClick: () => {} },
            })
          }
        >
          With action
        </Button>
      </GalleryRow>

      <div id="ds-command" className="max-w-md scroll-mt-16">
        <Command className="bg-popover shadow-popover-sm">
          <CommandInput placeholder="Search everything…" />
          <CommandList>
            <CommandEmpty>No results.</CommandEmpty>
            <CommandGroup heading="Go to">
              <CommandItem>
                <LayoutDashboardIcon />
                Overview
                <CommandShortcut>G O</CommandShortcut>
              </CommandItem>
              <CommandItem>
                <KeyRoundIcon />
                API tokens
              </CommandItem>
            </CommandGroup>
            <CommandSeparator />
            <CommandGroup heading="Actions">
              <CommandItem>
                <SettingsIcon />
                Tools &amp; Settings
              </CommandItem>
            </CommandGroup>
          </CommandList>
        </Command>
      </div>
    </GallerySection>
  )
}
