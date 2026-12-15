export default function App() {
  return (
    <Column className="w-full min-h-screen bg-slate-900 p-4 gap-4">
      <Text className="text-2xl font-bold text-white">Native Android</Text>
      <Card className="w-full rounded-xl bg-white p-4">
        <Text className="text-lg font-semibold text-blue-600">TSX styling</Text>
        <Text style={{ color: "#374151", fontSize: 14 }}>
          Static Tailwind and inline styles are translated to native Compose properties.
        </Text>
      </Card>
      <Button className="w-full rounded-lg bg-blue-600 text-white">Continue</Button>
    </Column>
  );
}
