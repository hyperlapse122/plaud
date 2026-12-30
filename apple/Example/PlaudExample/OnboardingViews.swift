import Plaud
import SwiftUI

struct WelcomeView: View {
    let model: AppModel

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                Image(systemName: "waveform")
                    .font(.system(size: 52, weight: .semibold))
                    .foregroundStyle(.tint)
                    .accessibilityHidden(true)

                VStack(alignment: .leading, spacing: 12) {
                    Text(t("welcomeTitle"))
                        .font(.largeTitle.bold())
                        .accessibilityAddTraits(.isHeader)
                    Text(t("welcomeText")).font(.body)
                    #if os(iOS)
                    Text(t("backupNote"))
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                    #endif
                }

                VStack(alignment: .leading, spacing: 12) {
                    NavigationLink {
                        SignInView(model: model)
                    } label: {
                        Label(t("signIn"), systemImage: "person.crop.circle")
                            .frame(maxWidth: .infinity, minHeight: 34)
                    }
                    .buttonStyle(.borderedProminent)
                    .accessibilityIdentifier("sign-in")

                    Button {
                        model.enterSimulation()
                    } label: {
                        Label(t("trySimulator"), systemImage: "recordingtape")
                            .frame(maxWidth: .infinity, minHeight: 34)
                    }
                    .buttonStyle(.bordered)
                    .accessibilityIdentifier("try-simulation")
                }
            }
            .frame(maxWidth: 480, alignment: .leading)
            .padding(24)
            .padding(.vertical, 28)
            .frame(maxWidth: .infinity)
        }
        #if os(iOS)
        .background(Color(uiColor: .systemGroupedBackground))
        #endif
    }
}

struct SignInView: View {
    let model: AppModel
    @State private var email = ""
    @State private var password = ""
    @State private var responseKey = ""
    @State private var showPassword = false
    @State private var working = false
    @State private var problem: String?
    @FocusState private var field: Field?

    private enum Field { case email, password, responseKey }

    var body: some View {
        Form {
            Section {
                Text(t("signInNote"))
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
            Section {
                VStack(alignment: .leading, spacing: 6) {
                    Text(t("email")).font(.subheadline)
                    TextField(t("email"), text: $email)
                        .textContentType(.username)
                        #if os(iOS)
                        .keyboardType(.emailAddress)
                        .textInputAutocapitalization(.never)
                        #endif
                        .autocorrectionDisabled()
                        .submitLabel(.next)
                        .focused($field, equals: .email)
                        .onSubmit { field = .password }
                }
                VStack(alignment: .leading, spacing: 6) {
                    Text(t("password")).font(.subheadline)
                    Group {
                        if showPassword {
                            TextField(t("password"), text: $password)
                                #if os(iOS)
                                .textInputAutocapitalization(.never)
                                #endif
                                .autocorrectionDisabled()
                        } else {
                            SecureField(t("password"), text: $password)
                        }
                    }
                    .textContentType(.password)
                    .focused($field, equals: .password)
                    .submitLabel(.next)
                    .onSubmit { field = .responseKey }
                }
                Toggle(t("showPassword"), isOn: $showPassword)
                VStack(alignment: .leading, spacing: 6) {
                    Text(t("responseKey")).font(.subheadline)
                    SecureField(t("responseKey"), text: $responseKey)
                        #if os(iOS)
                        .textInputAutocapitalization(.never)
                        #endif
                        .autocorrectionDisabled()
                        .focused($field, equals: .responseKey)
                        .submitLabel(.go)
                        .onSubmit(submit)
                }
            } footer: {
                // A Form footer shows only the first of several sibling views.
                VStack(alignment: .leading, spacing: 6) {
                    Text(t("responseKeyNote"))
                    Text(t("signInPasswordNote"))
                }
            }

            Section {
                if let problem {
                    Label(t(problem), systemImage: "exclamationmark.circle")
                        .foregroundStyle(.red)
                        .accessibilityIdentifier("sign-in-problem")
                }
                Button(action: submit) {
                    if working { ProgressView(t("signingIn")) }
                    else { Text(t("signIn")) }
                }
                .disabled(working)
            }
        }
        .navigationTitle(t("signIn"))
    }

    private func submit() {
        guard !working else { return }
        let address = email.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !address.isEmpty && !password.isEmpty else {
            problem = "enterCredentials"
            field = address.isEmpty ? .email : .password
            return
        }
        let key = responseKey.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !key.isEmpty else {
            problem = "responseKeyMissing"
            field = .responseKey
            return
        }
        field = nil
        working = true
        problem = nil
        let submittedPassword = password
        Task {
            defer { working = false }
            do {
                try await model.signIn(email: address, password: submittedPassword, responseKey: key)
                password = ""
                responseKey = ""
            } catch {
                problem = AppProblem.key(for: error)
                AccessibilityNotification.Announcement(t(problem ?? "unexpected")).post()
            }
        }
    }
}

struct ChooseDeviceView: View {
    let model: AppModel
    @State private var notice: Notice?

    var body: some View {
        List {
            Section {
                if model.connection == .connecting {
                    ProgressView(t("preparing"))
                } else if model.problem == nil {
                    ProgressView(t("searching"))
                }
                ConnectionRecovery(model: model)
                if model.problem != nil {
                    Button(t("searchAgain")) { model.search() }
                }
            } footer: {
                Text(t("searchHint"))
            }

            if !model.nearby.isEmpty {
                Section {
                    ForEach(model.nearby) { device in
                        Button {
                            select(device)
                        } label: {
                            Label {
                                VStack(alignment: .leading, spacing: 4) {
                                    Text("Plaud Note Pro ·· \(device.advertisement.serial.suffix(4))")
                                    if device.advertisement.bound == false {
                                        Text(t("unregistered"))
                                            .font(.subheadline)
                                            .foregroundStyle(.secondary)
                                    }
                                }
                            } icon: {
                                Image(systemName: "recordingtape")
                            }
                        }
                        .disabled(model.connection == .connecting)
                    }
                }
            }
        }
        .navigationTitle(t("chooseDevice"))
        .toolbar {
            ToolbarItem(placement: trailingToolbarPlacement) {
                Button(t("signOut")) {
                    notice = Notice(t("signOutTitle"), message: t("signOutText"), accept: t("signOut"), destructive: true) {
                        Task {
                            do { try await model.signOut() }
                            catch { notice = Notice(error: error) }
                        }
                    }
                }
            }
        }
        .alert(item: $notice) { $0.alert }
        .onAppear { model.search() }
        .onDisappear { model.stopChoosing() }
    }

    private func select(_ device: NearbyNotePro) {
        if device.advertisement.bound == false {
            notice = Notice(t("registerTitle"), message: t("registerText"), accept: t("register")) {
                model.choose(device, allowRegistration: true)
            }
        } else {
            model.choose(device, allowRegistration: false)
        }
    }
}
