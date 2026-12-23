import { useState } from "react"
import {
  ArrowUpRightIcon,
  MoreHorizontalIcon,
  PlusIcon,
  SearchIcon,
  Trash2Icon,
} from "lucide-react"

import { SegmentedControl } from "@/components/shared/segmented-control"
import { Avatar, AvatarFallback } from "@/components/ui/avatar"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import { Combobox } from "@/components/ui/combobox"
import { DatePicker } from "@/components/ui/date-picker"
import { Input } from "@/components/ui/input"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "@/components/ui/input-group"
import { Kbd } from "@/components/ui/kbd"
import { Label } from "@/components/ui/label"
import { Progress } from "@/components/ui/progress"
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group"
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select"
import { Separator } from "@/components/ui/separator"
import { Skeleton } from "@/components/ui/skeleton"
import { Switch } from "@/components/ui/switch"
import { Textarea } from "@/components/ui/textarea"

import { GalleryRow, GallerySection } from "./gallery-section"

const VARIANTS = [
  "primary",
  "outline",
  "secondary",
  "ghost",
  "destructive",
  "link",
] as const
const SIZES = ["3xs", "2xs", "xs", "sm", "md", "lg"] as const
const ICON_SIZES = [
  "icon-3xs",
  "icon-2xs",
  "icon-xs",
  "icon-sm",
  "icon",
  "icon-lg",
] as const
const BADGES = [
  "default",
  "primary",
  "secondary",
  "outline",
  "destructive",
  "success",
  "warning",
  "info",
  "purple",
] as const

function Buttons() {
  return (
    <div id="ds-buttons" className="stack gap-4">
      {VARIANTS.map((variant) => (
        <GalleryRow key={variant} label={variant}>
          {SIZES.map((size) => (
            <Button key={size} variant={variant} size={size}>
              Button {size}
            </Button>
          ))}
        </GalleryRow>
      ))}
      <GalleryRow label="leading icon">
        {SIZES.map((size) => (
          <Button key={size} variant="outline" size={size}>
            <PlusIcon />
            Create
          </Button>
        ))}
      </GalleryRow>
      <GalleryRow label="trailing icon">
        {SIZES.map((size) => (
          <Button key={size} variant="outline" size={size}>
            Docs
            <ArrowUpRightIcon data-icon="inline-end" />
          </Button>
        ))}
      </GalleryRow>
      <GalleryRow label="icon only">
        {ICON_SIZES.map((size) => (
          <Button key={size} variant="ghost" size={size} aria-label="More">
            <MoreHorizontalIcon />
          </Button>
        ))}
        {ICON_SIZES.map((size) => (
          <Button key={size} variant="outline" size={size} aria-label="Add">
            <PlusIcon />
          </Button>
        ))}
      </GalleryRow>
      <GalleryRow label="states">
        <Button size="sm">
          <PlusIcon />
          Create key
        </Button>
        <Button size="sm" disabled>
          Disabled
        </Button>
        <Button size="sm" variant="outline" disabled>
          Disabled
        </Button>
        <Button size="sm" loading>
          Saving
        </Button>
        <Button size="sm" variant="outline" loading>
          Saving
        </Button>
        <Button size="sm" variant="destructive">
          <Trash2Icon />
          Delete
        </Button>
      </GalleryRow>
    </div>
  )
}

function Badges() {
  return (
    <div id="ds-badges" className="stack gap-4">
      {(["lg", "md", "sm", "xs"] as const).map((size) => (
        <GalleryRow key={size} label={`badge ${size}`}>
          {BADGES.map((variant) => (
            <Badge key={variant} variant={variant} size={size}>
              {variant}
            </Badge>
          ))}
        </GalleryRow>
      ))}
    </div>
  )
}

function Switches() {
  const [on, setOn] = useState(true)
  return (
    <div id="ds-switch" className="stack gap-4">
      {(["2xs", "xs", "sm", "md", "lg"] as const).map((size) => (
        <GalleryRow key={size} label={`switch ${size}`}>
          <Switch size={size} checked={on} onCheckedChange={setOn} />
          <Switch
            size={size}
            checked={!on}
            onCheckedChange={(v) => setOn(!v)}
          />
          <Switch size={size} checked disabled />
          <Switch size={size} disabled />
        </GalleryRow>
      ))}
    </div>
  )
}

function Checks() {
  return (
    <div id="ds-checkbox" className="stack gap-4">
      {(["md", "sm"] as const).map((size) => (
        <GalleryRow key={size} label={`checkbox ${size}`}>
          <Checkbox size={size} defaultChecked aria-label="Checked" />
          <Checkbox size={size} aria-label="Unchecked" />
          <Checkbox size={size} checked="indeterminate" aria-label="Mixed" />
          <Checkbox size={size} disabled aria-label="Disabled" />
          <Checkbox
            size={size}
            defaultChecked
            disabled
            aria-label="Disabled on"
          />
        </GalleryRow>
      ))}
      <GalleryRow label="with label">
        <div className="flex items-center gap-2">
          <Checkbox id="ds-cb-label" defaultChecked />
          <Label htmlFor="ds-cb-label">Send me a copy</Label>
        </div>
      </GalleryRow>
      <GalleryRow label="radio">
        <RadioGroup defaultValue="b" className="flex gap-4">
          {["a", "b", "c"].map((v) => (
            <div key={v} className="flex items-center gap-2">
              <RadioGroupItem value={v} id={`ds-radio-${v}`} />
              <Label htmlFor={`ds-radio-${v}`}>Option {v.toUpperCase()}</Label>
            </div>
          ))}
        </RadioGroup>
      </GalleryRow>
    </div>
  )
}

function Inputs() {
  return (
    <div id="ds-inputs" className="stack gap-4">
      {(["2xs", "xs", "sm", "md", "lg"] as const).map((size) => (
        <GalleryRow key={size} label={`input ${size}`}>
          <Input size={size} placeholder="Placeholder" className="w-56" />
          <Input size={size} defaultValue="Value" className="w-56" />
        </GalleryRow>
      ))}
      <GalleryRow label="states">
        <Input placeholder="Disabled" disabled className="w-56" />
        <Input defaultValue="Invalid" aria-invalid className="w-56" />
        <InputGroup className="w-64">
          <InputGroupAddon>
            <SearchIcon />
          </InputGroupAddon>
          <InputGroupInput placeholder="Search…" />
          <InputGroupAddon align="inline-end">
            <Kbd>⌘K</Kbd>
          </InputGroupAddon>
        </InputGroup>
      </GalleryRow>
      <GalleryRow label="textarea">
        <Textarea placeholder="Describe the change…" className="w-[28rem]" />
      </GalleryRow>
    </div>
  )
}

function Selects() {
  return (
    <div id="ds-select" className="stack gap-4">
      {(["2xs", "xs", "sm", "md", "lg"] as const).map((size) => (
        <GalleryRow key={size} label={`select ${size}`}>
          <Select defaultValue="en">
            <SelectTrigger
              size={size}
              className="w-48"
              id={size === "md" ? "ds-select-trigger" : undefined}
            >
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="en">English</SelectItem>
              <SelectItem value="tr">Türkçe</SelectItem>
              <SelectItem value="de">Deutsch</SelectItem>
            </SelectContent>
          </Select>
          <Select>
            <SelectTrigger size={size} variant="ghost" className="w-48">
              <SelectValue placeholder="Ghost trigger" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="a">First</SelectItem>
              <SelectItem value="b">Second</SelectItem>
            </SelectContent>
          </Select>
        </GalleryRow>
      ))}
    </div>
  )
}

const CUSTOMERS = [
  { value: "1", label: "Alpine Gear", hint: "info@alpinegear.example" },
  { value: "2", label: "Blue Lotus", hint: "hello@bluelotus.example" },
  { value: "3", label: "Harbor Studio", hint: "hello@harborstudio.example" },
]

function Pickers() {
  return (
    <div id="ds-pickers" className="stack gap-4">
      <GalleryRow label="combobox">
        <Combobox
          className="w-72"
          options={CUSTOMERS}
          pinned={{ value: "none", label: "No customer" }}
          placeholder="Select a customer"
        />
        <Combobox
          className="w-56"
          size="sm"
          options={CUSTOMERS}
          defaultValue="3"
        />
        <Combobox
          className="w-56"
          options={CUSTOMERS}
          placeholder="Disabled"
          disabled
        />
      </GalleryRow>
      <GalleryRow label="date">
        <DatePicker className="w-56" defaultValue="2027-12-30" />
        <DatePicker className="w-48" size="sm" />
        <DatePicker className="w-56" defaultValue="2027-12-30" disabled />
      </GalleryRow>
    </div>
  )
}

function Segmented() {
  const [period, setPeriod] = useState<"day" | "week" | "month">("week")
  return (
    <div id="ds-segmented" className="stack gap-4">
      {(["md", "sm"] as const).map((size) => (
        <GalleryRow key={size} label={`segmented ${size}`}>
          <SegmentedControl
            size={size}
            value={period}
            onValueChange={setPeriod}
            aria-label="Period"
            options={[
              { value: "day", label: "Day" },
              { value: "week", label: "Week" },
              { value: "month", label: "Month" },
            ]}
          />
        </GalleryRow>
      ))}
    </div>
  )
}

function Misc() {
  return (
    <div id="ds-misc" className="stack gap-4">
      <GalleryRow label="kbd">
        <Kbd>⌘</Kbd>
        <Kbd>K</Kbd>
        <Kbd>Esc</Kbd>
        <Kbd appearance="plain">⌘K</Kbd>
      </GalleryRow>
      <GalleryRow label="avatar">
        <Avatar size="sm">
          <AvatarFallback>DR</AvatarFallback>
        </Avatar>
        <Avatar>
          <AvatarFallback>DR</AvatarFallback>
        </Avatar>
        <Avatar size="lg">
          <AvatarFallback>DR</AvatarFallback>
        </Avatar>
      </GalleryRow>
      <GalleryRow label="skeleton">
        <Skeleton className="h-5 w-40" />
        <Skeleton className="size-8 rounded-full" />
      </GalleryRow>
      <GalleryRow label="progress">
        <Progress value={64} className="w-64" />
      </GalleryRow>
      <GalleryRow label="separator">
        <div className="w-64">
          <Separator />
        </div>
      </GalleryRow>
    </div>
  )
}

export function ControlsSection() {
  return (
    <GallerySection id="controls" title="Controls">
      <Buttons />
      <Badges />
      <Switches />
      <Checks />
      <Inputs />
      <Selects />
      <Pickers />
      <Segmented />
      <Misc />
    </GallerySection>
  )
}
